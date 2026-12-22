//! Interest filtering, delivery order, coalescing and generation reuse.

use super::*;
use protocol::{
    character::{self, Benefits, Definitions},
    create::CreatePlayer,
};

/// Builds one controlled test survivor at the given server-assigned `id`.
///
/// Returns the world presence and UDP viewer with a mailbox of `capacity`.
///
/// # Errors
///
/// Propagates an incompatible sanitized character or appearance layout.
///
/// # Panics
///
/// Requires nonzero channel capacity.
fn pair(id: i16, capacity: usize) -> anyhow::Result<(Presence, Viewer)> {
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    request.worn.clear();
    let mut definitions = Definitions::default();
    definitions
        .professions
        .insert(request.profession.to_owned(), Benefits::default());
    let bytes = character::initial(&request, [1200.5, 3400.5, 0.0], &definitions)?;
    Ok(Presence::pair(
        OnlineId(id),
        "Survivor",
        13,
        Appearance::from_character(&bytes, &definitions)?,
        capacity,
    ))
}

/// An introduction precedes motion and the timeout precedes a reused slot.
///
/// # Errors
///
/// Propagates invalid character, motion, receipt or mailbox state.
///
/// # Panics
///
/// Fails on self-echo, wrong channels, stale updates or a missing delivery barrier.
#[test]
fn generation_barriers() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let now = Instant::now();
    let (a, mut first) = pair(0, 8)?;
    let (b, mut second) = pair(4, 8)?;
    let position = [1200.5, 3400.5, 0.0];
    hub.enter(SessionId(10), position, a);
    hub.enter(SessionId(11), position, b);
    first.refresh(now)?;
    second.refresh(now)?;
    assert_eq!(first.order, [OnlineId(4)]);
    assert_eq!(second.order, [OnlineId(0)]);
    let id = OnlineId(4);
    let subject = SessionId(11);
    let track = first.tracks.get_mut(&id).unwrap();
    let (intro, mode) = track.next(id, now)?.unwrap();
    assert_eq!(&intro[..5], &[0x86, 0, 7, 0, 4]);
    assert_eq!(mode, Mode::Ordered(Channel(0)));
    track.pending = true;
    let idle = Motion::decode(include_bytes!(
        "../../../../protocol/tests/fixtures/movement-idle.bin"
    ))?;
    let walk = Motion::decode(include_bytes!(
        "../../../../protocol/tests/fixtures/movement-walk.bin"
    ))?;
    hub.update(subject, idle);
    hub.update(subject, walk);
    assert!(track.next(id, now)?.is_none());
    first.acknowledge(ReceiptId(6))?;
    let track = first.tracks.get_mut(&id).unwrap();
    let (motion, mode) = track.next(id, now)?.unwrap();
    assert_eq!(&*motion, walk.encode(id)?);
    assert_eq!(mode, Mode::Ordered(Channel(5)));
    assert!(track.next(id, now)?.is_none());
    hub.update(subject, walk);
    assert!(track.next(id, now)?.is_some());
    track.pending = true;
    hub.leave(subject);
    let (c, _third) = pair(4, 8)?;
    hub.enter(SessionId(12), position, c);
    first.refresh(now)?;
    assert!(first.tracks.get_mut(&id).unwrap().next(id, now)?.is_none());
    first.acknowledge(ReceiptId(6))?;
    let track = first.tracks.get_mut(&id).unwrap();
    let (timeout, mode) = track.next(id, now)?.unwrap();
    assert_eq!(&*timeout, player_timeout(id)?);
    assert_eq!(mode, Mode::Reliable);
    track.pending = true;
    assert!(track.next(id, now)?.is_none());
    first.acknowledge(ReceiptId(6))?;
    let track = first.tracks.get_mut(&id).unwrap();
    assert_eq!(track.next(id, now)?.unwrap().0, intro);
    assert_eq!(track.shown, Some(SessionId(12)));
    hub.leave(SessionId(12));
    assert_eq!(&*track.next(id, now)?.unwrap().0, player_timeout(id)?);
    assert!(track.next(id, now)?.is_none());
    Ok(())
}

/// Requests are confined to current directed interest, including on range exit.
///
/// # Errors
///
/// Propagates invalid character, motion or mailbox state.
///
/// # Panics
///
/// Fails on discovery of hidden players or movement outside the loaded view.
#[test]
fn visible_requests_only() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (observer, mut viewer) = pair(0, 8)?;
    let (subject, _peer) = pair(4, 8)?;
    let now = Instant::now();
    let id = OnlineId(4);
    let a = SessionId(1);
    let b = SessionId(2);
    hub.enter(a, [1200.0, 3400.0, 0.0], observer);
    hub.enter(b, [1300.0, 3400.0, 0.0], subject);
    hub.refresh(a, b);
    hub.refresh(a, a);
    viewer.request(id);
    viewer.refresh(now)?;
    assert!(viewer.tracks.is_empty());
    let idle = Motion::decode(include_bytes!(
        "../../../../protocol/tests/fixtures/movement-idle.bin"
    ))?;
    hub.update(b, idle);
    viewer.refresh(now)?;
    let track = viewer.tracks.get_mut(&id).unwrap();
    let (first, _) = track.next(id, now)?.unwrap();
    viewer.request(id);
    assert!(viewer.tracks[&id].feed.as_ref().unwrap().requested);
    hub.refresh(a, b);
    viewer.refresh(now)?;
    assert_eq!(
        viewer
            .tracks
            .get_mut(&id)
            .unwrap()
            .next(id, now)?
            .unwrap()
            .0,
        first
    );
    let mut far = *include_bytes!("../../../../protocol/tests/fixtures/movement-idle.bin");
    far[6..10].copy_from_slice(&1300.0_f32.to_be_bytes());
    hub.update(b, Motion::decode(&far)?);
    hub.refresh(a, b);
    viewer.refresh(now)?;
    let track = viewer.tracks.get_mut(&id).unwrap();
    assert!(track.next(id, now)?.is_none());
    assert!(track.next(id, now + EXPIRY)?.is_none());
    assert!(track.feed.is_none());
    assert!(track.shown.is_none());
    Ok(())
}

/// Saturating one control mailbox does not stall the other observers.
///
/// # Errors
///
/// Propagates invalid character or unexpected mailbox failure.
///
/// # Panics
///
/// Fails if a saturated observer silently loses a lifecycle event.
#[test]
fn slow_observer_isolated() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut slow) = pair(0, 1)?;
    let (b, mut good) = pair(4, 4)?;
    let (c, _other) = pair(8, 4)?;
    let position = [1200.5, 3400.5, 0.0];
    for (generation, presence) in [(1, a), (2, b), (3, c)] {
        hub.enter(SessionId(generation), position, presence);
    }
    let now = Instant::now();
    slow.refresh(now)?;
    assert!(matches!(slow.refresh(now), Err(SessionError::Limit)));
    good.refresh(now)?;
    assert_eq!(good.tracks.len(), 2);
    Ok(())
}

/// One thousand and twenty-four simulated IDs form 512 isolated pairs.
///
/// The test covers fan-out and coalescing independently of wire slot allocation.
///
/// # Errors
///
/// Propagates an invalid avatar, report, mailbox or encoding.
///
/// # Panics
///
/// Fails if a viewer receives a distant report, misses a neighbor, queues
/// old motion, or keeps a departed survivor.
#[test]
fn sparse_relay_population() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let mut peers = Vec::new();
    let now = Instant::now();
    for i in 0..1024_u16 {
        let session = SessionId(u64::from(i));
        let (presence, viewer) = pair(i16::try_from(i)?, 4)?;
        let x = 128.0 * f32::from(i / 2 % 32) + f32::from(i % 2) + 8.0;
        let y = 128.0 * f32::from(i / 64) + 8.0;
        hub.enter(session, [x, y, 0.0], presence);
        peers.push((session, viewer, x, y));
    }
    for (session, _, x, y) in &peers {
        let mut body = *include_bytes!("../../../../protocol/tests/fixtures/movement-idle.bin");
        body[10..14].copy_from_slice(&y.to_be_bytes());
        for step in 1..=4_u8 {
            body[6..10].copy_from_slice(&(x + f32::from(step) / 8.0).to_be_bytes());
            hub.update(*session, Motion::decode(&body)?);
        }
    }
    for (session, viewer, _, _) in &mut peers {
        viewer.refresh(now)?;
        let peer = OnlineId(i16::try_from(session.0 ^ 1)?);
        assert_eq!(viewer.order, [peer]);
        let track = viewer.tracks.get_mut(&peer).unwrap();
        assert_eq!(track.next(peer, now)?.unwrap().1, Mode::Ordered(Channel(0)));
        let body = track.next(peer, now)?.unwrap().0;
        assert_eq!(body[3..5], peer.0.to_be_bytes());
        let x = f32::from(peer.0 / 2 % 32) * 128.0 + f32::from(peer.0 % 2) + 8.5;
        assert_eq!(body[6..10], x.to_be_bytes());
        assert!(track.next(peer, now)?.is_none());
    }
    for [(departing, ..), (_, observer, ..)] in peers.as_chunks_mut::<2>().0 {
        hub.leave(*departing);
        let id = OnlineId(i16::try_from(departing.0)?);
        let track = observer.tracks.get_mut(&id).unwrap();
        assert_eq!(&*track.next(id, now)?.unwrap().0, player_timeout(id)?);
    }
    Ok(())
}
