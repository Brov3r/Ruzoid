//! Paired window changes through the tick, SQLite worker, restart and delivery.

use super::*;
use crate::{events::Decision, udp::replication::windows::Changes};

#[path = "doors.rs"]
mod doors;

#[path = "object_actions.rs"]
mod object_actions;

#[path = "openings.rs"]
mod openings;

#[path = "lamps.rs"]
mod lamps;

/// Known west pane with glass just across an eight-tile chunk boundary.
const HOST: [f32; 3] = [10768.5, 10248.5, 0.0];
/// Other active generation sharing the window.
const PEER: SessionId = SessionId(93);

/// Binds the context menu recording to the owner and the cross-chunk test pane.
///
/// # Panics
///
/// Requires the documented 81-byte window request.
fn timed_request() -> Vec<u8> {
    let mut body = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/window-smash.bin"
    ))
    .to_vec();
    body[41..43].copy_from_slice(&4_i16.to_be_bytes());
    body[57..61].copy_from_slice(&10768_i32.to_be_bytes());
    body[61..65].copy_from_slice(&10248_i32.to_be_bytes());
    body
}

/// Tests the delayed window path without any client-side glass or damage report.
///
/// # Errors
///
/// Propagates fixture, storage, transport or worker failure.
///
/// # Panics
///
/// Fails on early publication, duplicate work or inconsistent actor and witness state.
#[test]
fn timed_window_commits_injury_and_pane_together() -> anyhow::Result<()> {
    let (mut scene, mut witness) = room()?;
    let request = timed_request();
    let (jobs, mut pending) = mpsc::channel(1);
    let mut session = transport()?;
    scene.hub.dispatch(OWNER, &request)?;
    let accept = Packet::TimedResult {
        action: ActionId(4),
        player: OnlineId(4),
        duration: Some(700),
    };
    assert_eq!(
        drain(&mut scene.viewer, &mut session)?,
        [(1, accept.encode()?)]
    );
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    assert!(scene.hub.dispatch(OWNER, &scene.unequip()).is_err());
    for report in pair() {
        scene.hub.dispatch(PEER, &report)?;
    }
    scene.hub.settle_windows(&jobs, 17);
    assert!(pending.is_empty() && delivered(&mut witness)?.is_empty());
    std::thread::sleep(Duration::from_millis(710));
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = pending.try_recv()? else {
        panic!("missing timed window job")
    };
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(4)).encode()?)?;
    job.run(&mut scene.db);
    assert_eq!(scene.live().health(), [100.0; 17]);
    assert!(delivered(&mut witness)?.is_empty());
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(scene.live().health(), scene.saved()?.health());
    assert_eq!(
        scene
            .live()
            .health()
            .iter()
            .filter(|&&value| value < 100.0)
            .count(),
        1
    );
    assert_eq!(delivered(&mut witness)?, pair());
    assert!(!Changes::load(&scene.db, 17)?.is_empty());
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [Notice::Started(_, _), Notice::Applied(_)]
        ))
    });
    Ok(())
}

/// Exercises the solo client's west window above a bed, including restart.
///
/// # Errors
///
/// Propagates setup, dispatch, delivery and storage failures.
///
/// # Panics
///
/// Fails on a direct claim, unsolicited glass, duplicate outcome or stale bed.
#[test]
fn timed_bed_window_never_creates_glass() -> anyhow::Result<()> {
    let (mut scene, mut witness) = room()?;
    let host = [10758.5, 10267.5, 0.0];
    for member in scene.hub.members.values_mut() {
        member.position = host;
    }
    // The later 81-byte requests differ from the original client capture
    // only in the action ID and square, before binding the actor to this test.
    let mut request = timed_request();
    request[57..61].copy_from_slice(&10758_i32.to_be_bytes());
    request[61..65].copy_from_slice(&10267_i32.to_be_bytes());
    let [mut smash, mut glass] = pair();
    smash[6..14].copy_from_slice(&request[57..65]);
    glass[3..7].copy_from_slice(&10757_i32.to_be_bytes());
    glass[7..11].copy_from_slice(&10267_i32.to_be_bytes());
    assert!(scene.hub.dispatch(OWNER, &smash).is_err());
    assert!(scene.hub.dispatch(OWNER, &glass).is_err());
    // Two cells west is beyond both legitimate sides of the pane.
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] -= 2.0;
    scene.hub.dispatch(OWNER, &request)?;
    assert!(!scene.hub.windows.timed(OWNER));
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    scene.hub.members.get_mut(&OWNER).unwrap().position = host;
    request[3] = 59;
    scene.hub.dispatch(OWNER, &request)?;
    let (jobs, mut pending) = mpsc::channel(1);
    std::thread::sleep(Duration::from_millis(710));
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = pending.try_recv()? else {
        panic!("missing window write")
    };
    assert!(delivered(&mut witness)?.is_empty());
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(
        delivered(&mut witness)?.as_slice(),
        std::slice::from_ref(&smash)
    );
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [
                Notice::Started(_, _),
                Notice::Applied(Event {
                    session: OWNER,
                    action: Action::SmashWindow {
                        reference: Some(ActionId(59)),
                        glass: None,
                        ..
                    }
                })
            ]
        ));
    });
    assert!(Changes::load(&scene.db, 18)?.is_empty());
    let mut fresh = Hub {
        windows: Changes::load(&scene.db, 17)?,
        ..Hub::default()
    };
    let (presence, mut late) =
        Presence::pair(OnlineId(12), "Late", 13, scene.live().appearance()?, 16);
    fresh.enter(SessionId(153), host, presence);
    fresh.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut late)?, [smash]);
    scene
        .db
        .execute("UPDATE smashed_windows_over_beds SET bed_x=bed_x+1", [])?;
    assert!(Changes::load(&scene.db, 17).is_err());
    Ok(())
}

/// Binds the captured building action to a verified pane at `x`, `y` and `index`.
///
/// # Panics
///
/// Requires the original 81-byte window layout.
fn at_pane(x: i32, y: i32, index: i16) -> Vec<u8> {
    let mut request = timed_request();
    request[55..57].copy_from_slice(&index.to_be_bytes());
    request[57..61].copy_from_slice(&x.to_be_bytes());
    request[61..65].copy_from_slice(&y.to_be_bytes());
    request
}

/// Commits the accepted strike in `scene` and checks for one durable worker result.
///
/// # Errors
///
/// Propagates queue errors after the action deadline.
///
/// # Panics
///
/// Fails on duplicate submissions, an unexpected transaction or failed application.
fn finish_strike(scene: &mut Scene) -> anyhow::Result<()> {
    let (jobs, mut pending) = mpsc::channel(2);
    std::thread::sleep(Duration::from_millis(710));
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = pending.try_recv()? else {
        panic!("missing window write")
    };
    assert!(pending.is_empty());
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert!(pending.is_empty() && !scene.hub.windows.is_empty());
    Ok(())
}

/// A strike from the bed lands glass at the pane and excludes competing host strikes.
///
/// # Errors
///
/// Propagates dispatch, queue, projection, storage and reload errors.
///
/// # Panics
///
/// Fails if the wrong side receives glass, the observer misses the pane or replay differs.
#[test]
fn reverse_window_bed() -> anyhow::Result<()> {
    let (mut scene, mut witness) = room()?;
    let request = at_pane(10774, 10275, 2);
    let host = [10774.5, 10275.5, 0.0];
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10773.46, 10275.57, 0.0];
    scene.hub.members.get_mut(&PEER).unwrap().position = host;
    scene.hub.dispatch(OWNER, &request)?;
    assert!(scene.hub.windows.timed(OWNER));
    let mut competing = request.clone();
    competing[41..43].copy_from_slice(&8_i16.to_be_bytes());
    scene.hub.dispatch(PEER, &competing)?;
    assert!(!scene.hub.windows.timed(PEER));
    let declined = drain(&mut witness, &mut transport()?)?;
    assert_eq!(
        declined,
        [(
            1,
            reject_action(ActionId(request[3]), OnlineId(8))?.to_vec()
        )]
    );
    finish_strike(&mut scene)?;
    let [mut smash, mut glass] = pair();
    smash[6..14].copy_from_slice(&request[57..65]);
    glass[3..11].copy_from_slice(&request[57..65]);
    let expected = [smash, glass];
    assert_eq!(delivered(&mut witness)?, expected);
    let mut fresh = Hub {
        windows: Changes::load(&scene.db, 17)?,
        ..Hub::default()
    };
    let (presence, mut late) =
        Presence::pair(OnlineId(12), "Late", 13, scene.live().appearance()?, 16);
    fresh.enter(SessionId(153), host, presence);
    let (jobs, _queue) = mpsc::channel(1);
    fresh.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut late)?, expected);
    scene
        .db
        .execute("UPDATE window_impacts SET target_x=target_x+1", [])?;
    assert!(Changes::load(&scene.db, 17).is_err());
    Ok(())
}

/// Two distinct panes sharing one landing create only one glass object.
///
/// # Errors
///
/// Propagates setup, delivery, transaction and reload failures.
///
/// # Panics
///
/// Fails if a second pane cannot break or duplicates the landing on replay.
#[test]
fn reverse_window_shared_landing() -> anyhow::Result<()> {
    let (mut scene, mut witness) = room()?;
    scene.db.execute(
        "INSERT INTO smashed_windows(reset_id,x,y,glass_x,glass_y) VALUES(17,6657,5265,6657,5264)",
        [],
    )?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    let position = [6656.5, 5264.5, 0.0];
    for member in scene.hub.members.values_mut() {
        member.position = position;
    }
    scene.hub.dispatch(OWNER, &at_pane(6657, 5264, 2))?;
    finish_strike(&mut scene)?;
    let second = delivered(&mut witness)?;
    assert_eq!(second.len(), 1);
    assert_eq!(second[0][2], 89);
    let mut fresh = Hub {
        windows: Changes::load(&scene.db, 17)?,
        ..Hub::default()
    };
    let (presence, mut late) =
        Presence::pair(OnlineId(12), "Late", 13, scene.live().appearance()?, 16);
    fresh.enter(SessionId(153), position, presence);
    let (jobs, _queue) = mpsc::channel(1);
    fresh.settle_windows(&jobs, 17);
    let replay = delivered(&mut late)?;
    assert_eq!(
        replay.iter().map(|b| b[2]).collect::<Vec<_>>(),
        [89, 89, 137]
    );
    Ok(())
}

/// From the west a dresser blocks glass without preventing the indexed pane from breaking.
///
/// # Errors
///
/// Propagates request, save, reload or delivery failures.
///
/// # Panics
///
/// Fails on an alias to the adjacent curtain, a wrong window index or a phantom glass object.
#[test]
fn reverse_window_dresser() -> anyhow::Result<()> {
    let (mut scene, mut witness) = room()?;
    for member in scene.hub.members.values_mut() {
        member.position = [10765.5, 10273.5, 0.0];
    }
    let mut curtain = at_pane(10766, 10273, 4);
    curtain[3] = 3;
    scene.hub.dispatch(OWNER, &curtain)?;
    assert!(!scene.hub.windows.timed(OWNER));
    let request = at_pane(10766, 10273, 3);
    scene.hub.dispatch(OWNER, &request)?;
    assert!(scene.hub.windows.timed(OWNER));
    finish_strike(&mut scene)?;
    let [mut smash, _] = pair();
    smash[4..14].copy_from_slice(&request[55..65]);
    assert_eq!(delivered(&mut witness)?, [smash]);
    assert!(!Changes::load(&scene.db, 17)?.is_empty());
    assert_ne!(scene.saved()?.health(), [100.0; 17]);
    Ok(())
}

/// Moving through the pane before the deadline invalidates the authorized side.
///
/// # Errors
///
/// Propagates setup, approval or delivery errors.
///
/// # Panics
///
/// Fails if a side switch can redirect the glass or apply a wound.
#[test]
fn reverse_window_side_change() -> anyhow::Result<()> {
    let (mut scene, mut witness) = room()?;
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] -= 1.0;
    scene.hub.dispatch(OWNER, &timed_request())?;
    assert!(scene.hub.windows.timed(OWNER));
    scene.hub.members.get_mut(&OWNER).unwrap().position = HOST;
    let (jobs, queue) = mpsc::channel(1);
    scene.hub.settle_windows(&jobs, 17);
    assert!(!scene.hub.windows.timed(OWNER));
    assert!(queue.is_empty() && delivered(&mut witness)?.is_empty());
    assert_eq!(scene.saved()?.health(), [100.0; 17]);
    Ok(())
}

/// A cancellation only consumes the exact pending reference and leaves no injury.
///
/// # Errors
///
/// Propagates fixture, queue or storage failure.
///
/// # Panics
///
/// Fails if a stale cancellation frees the claim or replay runs policy twice.
#[test]
fn timed_window_cancellation_and_replay() -> anyhow::Result<()> {
    let (mut scene, mut witness) = room()?;
    let request = timed_request();
    scene.hub.dispatch(OWNER, &request)?;
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(3)).encode()?)?;
    assert!(scene.hub.windows.timed(OWNER));
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(4)).encode()?)?;
    assert!(!scene.hub.windows.timed(OWNER));
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    let (jobs, pending) = mpsc::channel(1);
    scene.hub.settle_windows(&jobs, 17);
    assert!(pending.is_empty() && delivered(&mut witness)?.is_empty());
    assert!(Changes::load(&scene.db, 17)?.is_empty());
    assert_eq!(scene.saved()?.health(), [100.0; 17]);
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [Notice::Started(_, _), Notice::Cancelled(_)]
        ))
    });
    Ok(())
}

/// A veto or an intervening move must fail privately before storage.
///
/// # Errors
///
/// Propagates fixture, queue, encoding or storage errors.
///
/// # Panics
///
/// Fails if a cancelled change reaches the witness, damages the actor or sends Done.
#[test]
fn timed_window_veto_and_lost_range() -> anyhow::Result<()> {
    for veto in [true, false] {
        let (mut scene, mut witness) = room()?;
        if veto {
            Arc::get_mut(&mut scene.hub.events)
                .unwrap()
                .before(1, |_, _| Decision::Cancel);
        }
        scene.hub.dispatch(OWNER, &timed_request())?;
        scene.hub.members.get_mut(&OWNER).unwrap().position[1] += 1.0;
        let (jobs, pending) = mpsc::channel(1);
        scene.hub.settle_windows(&jobs, 17);
        let replies = drain(&mut scene.viewer, &mut transport()?)?;
        assert_eq!(replies.len(), if veto { 1 } else { 2 });
        assert_eq!(
            replies.last().unwrap().1,
            reject_action(ActionId(4), OnlineId(4))?
        );
        assert!(pending.is_empty() && delivered(&mut witness)?.is_empty());
        assert_eq!(scene.saved()?.health(), [100.0; 17]);
        assert!(Changes::load(&scene.db, 17)?.is_empty());
    }
    Ok(())
}
/// Independent sanitized glass report for the unsupported-address test.
const GLASS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../protocol/tests/fixtures/objects-glass.bin"
));

/// Rebinds the captured request pair to a supported pane and landing.
///
/// # Panics
///
/// Fails if the fixture no longer has the documented fields.
fn pair() -> [Vec<u8>; 2] {
    let mut smash = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/objects-window.bin"
    ))
    .to_vec();
    let mut glass = GLASS.to_vec();
    smash[4..6].copy_from_slice(&2_i16.to_be_bytes());
    smash[6..10].copy_from_slice(&10768_i32.to_be_bytes());
    smash[10..14].copy_from_slice(&10248_i32.to_be_bytes());
    glass[3..7].copy_from_slice(&10767_i32.to_be_bytes());
    glass[7..11].copy_from_slice(&10248_i32.to_be_bytes());
    [smash, glass]
}

/// Builds an isolated reset, two nearby characters and an outcome observer.
///
/// # Errors
///
/// Propagates fixture, database and admission failures.
///
/// # Panics
///
/// Requires an unshared event registry.
fn room() -> anyhow::Result<(Scene, Viewer)> {
    let mut scene = Scene::new()?;
    let peer = second(&mut scene, PEER)?;
    crate::bootstrap::restore(&scene.db)?;
    scene.db.execute("UPDATE world_state SET seed=17", [])?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    for member in scene.hub.members.values_mut() {
        member.position = HOST;
    }
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|notice| TIMELINE.with_borrow_mut(|v| v.push(notice)));
    Ok((scene, peer))
}

/// Returns reliable unordered application messages for `viewer`, sorted by ID.
///
/// # Errors
///
/// Propagates transport setup, delivery and framing errors.
///
/// # Panics
///
/// Fails on an unexpected datagram, reliability mode or fragment.
fn delivered(viewer: &mut Viewer) -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    viewer
        .delivery
        .poll(&viewer.tracks, &mut transport()?, &mut out, 16)?;
    let mut messages = Vec::new();
    for datagram in out {
        let Datagram::Data { records, .. } = Datagram::decode(&datagram)? else {
            panic!("expected data")
        };
        for record in records {
            assert!(matches!(record.delivery, Delivery::Reliable(_)));
            assert!(record.fragment.is_none());
            messages.push(record.body.to_vec());
        }
    }
    messages.sort();
    Ok(messages)
}

/// Publishes a private door-only reply and merges pane state in the same chunk on reload.
///
/// # Errors
///
/// Propagates valid storage, loading, dispatch and delivery failures.
///
/// # Panics
///
/// Fails on unsolicited, duplicate, stale or incorrectly ordered object states.
#[test]
fn door_snapshot_requires_request_and_merges_window_flags() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let (jobs, _) = mpsc::channel(1);
    let key = [1346, 1283];
    let request = ChunkObjectStateRequest {
        chunks: vec![key, key],
    }
    .encode()?;
    scene.db.execute_batch(
        "INSERT INTO door_states VALUES(17,10768,10267,3,0,1,1,42);
         INSERT INTO door_states VALUES(18,10768,10267,3,1,0,0,-1);",
    )?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.windows.schedule(PEER, key.map(i32::from));
    scene.hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut peer)?.is_empty());
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.settle_windows(&jobs, 17);
    let door = vec![
        0x86, 0, 215, 5, 66, 5, 3, 0, 24, 0, 3, 0, 0x20, 0x97, 0xce, 0, 7, 0, 1, 1, 0, 0, 0, 42,
        255, 255,
    ];
    assert_eq!(
        delivered(&mut peer)?.as_slice(),
        std::slice::from_ref(&door)
    );
    assert!(delivered(&mut scene.viewer)?.is_empty());

    scene.db.execute_batch(
        "INSERT INTO smashed_windows(reset_id,x,y,glass_x,glass_y) VALUES(17,10774,10270,10773,10270);
         INSERT INTO window_locks VALUES(17,10774,10270,2,1);",
    )?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.settle_windows(&jobs, 17);
    let mut mixed = door[..24].to_vec();
    mixed.extend([0, 54, 0, 2, 0x9a, 0x70, 0xc8, 0x10, 0, 1, 1, 255, 255]);
    let replies = delivered(&mut peer)?;
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[0][2], 89);
    assert_eq!(replies[1][2], 137);
    assert_eq!(replies[2], mixed);
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.members.get_mut(&PEER).unwrap().position = [1.0, 1.0, 0.0];
    scene.hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut peer)?.is_empty());
    TIMELINE.with_borrow(|events| assert!(events.is_empty()));
    Ok(())
}

/// Rejects unrelated addresses, garage sections, bad flags and invalid key identities.
///
/// # Errors
///
/// Propagates valid setup and corruption injection failures.
///
/// # Panics
///
/// Fails if a damaged or unverified door is admitted for publication.
#[test]
fn door_snapshot_rejects_mismatches_before_admission() -> anyhow::Result<()> {
    let (scene, _) = room()?;
    scene.db.execute_batch(
        "INSERT INTO door_states VALUES(17,10766,10264,2,0,0,0,-1);
         PRAGMA ignore_check_constraints=ON;",
    )?;
    assert!(Changes::load(&scene.db, 17)?.has_snapshots());
    for fields in [
        "object_index=3",
        "x=10769,y=10261",
        "x=10774,y=10270",
        "x=43534",
        "locked=2",
        "locked_by_key=1",
        "open=1,locked=1",
        "key_id=-2",
        "key_id=2147483648",
    ] {
        scene
            .db
            .execute(&format!("UPDATE door_states SET {fields}"), [])?;
        assert!(Changes::load(&scene.db, 17).is_err(), "{fields}");
        scene.db.execute("UPDATE door_states SET x=10766,y=10264,object_index=2,open=0,locked=0,locked_by_key=0,key_id=-1",[])?;
    }
    Ok(())
}

/// Replies only to a visible ID 216 with an exact lock record for the saved pane.
///
/// # Errors
///
/// Propagates valid setup, storage, request dispatch and delivery failures.
///
/// # Panics
///
/// Fails on assumed state, duplicate replies, distant delivery or an unrelated lock.
#[test]
fn window_lock_request_requires_saved_index_and_visibility() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let (jobs, _) = mpsc::channel(1);
    let [smash, _] = pair();
    let request = ChunkObjectStateRequest {
        chunks: vec![[1346, 1281], [1346, 1281]],
    }
    .encode()?;
    scene.db.execute_batch(
        "INSERT INTO smashed_windows(reset_id,x,y,glass_x,glass_y) VALUES(17,10768,10248,10767,10248);
         INSERT INTO window_locks VALUES(18,10768,10248,2,1);",
    )?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(
        delivered(&mut peer)?.as_slice(),
        std::slice::from_ref(&smash)
    );
    assert!(Changes::load(&scene.db, 18).is_err());
    scene
        .db
        .execute("INSERT INTO window_locks VALUES(17,10768,10248,2,0)", [])?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.settle_windows(&jobs, 17);
    let locks = vec![
        0x86, 0, 215, 5, 66, 5, 1, 0, 0, 0, 2, 0x9a, 0x70, 0xc8, 0x10, 0, 1, 0, 255, 255,
    ];
    assert_eq!(delivered(&mut peer)?, [smash, locks]);
    assert!(delivered(&mut scene.viewer)?.is_empty());
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.members.get_mut(&PEER).unwrap().position = [1.0, 1.0, 0.0];
    scene.hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut peer)?.is_empty());
    TIMELINE.with_borrow(|events| assert!(events.is_empty()));
    scene.db.execute(
        "UPDATE window_locks SET object_index=3 WHERE reset_id=17",
        [],
    )?;
    assert!(Changes::load(&scene.db, 17).is_err());
    scene.db.execute_batch(
        "PRAGMA ignore_check_constraints=ON;
        UPDATE window_locks SET object_index=2,locked=2 WHERE reset_id=17;",
    )?;
    assert!(Changes::load(&scene.db, 17).is_err());
    Ok(())
}

/// Tests reverse order, contention, one write, late entry and independent chunk replay.
///
/// # Errors
///
/// Propagates setup, validation, storage and transport errors.
///
/// # Panics
///
/// Fails on an early effect, duplicated policy, mixed generations or stale delivery.
#[test]
fn window_pair_commits_once_and_replays_both_chunks() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let [smash, glass] = pair();
    let (jobs, mut rx) = mpsc::channel(2);
    scene.hub.dispatch(OWNER, &glass)?;
    scene.hub.dispatch(OWNER, &glass)?;
    scene.hub.dispatch(PEER, &smash)?;
    scene.hub.settle_windows(&jobs, 17);
    assert!(rx.is_empty());
    scene.hub.dispatch(OWNER, &smash)?;
    scene.hub.dispatch(PEER, &glass)?;
    scene.hub.dispatch(OWNER, &smash)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = rx.try_recv()? else {
        panic!("missing window write")
    };
    assert!(rx.is_empty() && scene.hub.windows.is_empty());
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    assert!(delivered(&mut peer)?.is_empty());
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut scene.viewer)?, pair());
    assert_eq!(delivered(&mut peer)?, pair());
    scene.hub.dispatch(OWNER, &smash)?;
    scene.hub.dispatch(OWNER, &glass)?;
    scene.hub.settle_windows(&jobs, 17);
    assert!(rx.is_empty() && delivered(&mut peer)?.is_empty());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [Notice::Applied(Event {
                session: OWNER,
                action: Action::SmashWindow { .. }
            })]
        ))
    });

    assert!(Changes::load(&scene.db, 18)?.is_empty());
    let mut fresh = Hub {
        windows: Changes::load(&scene.db, 17)?,
        ..Hub::default()
    };
    let (presence, mut late) =
        Presence::pair(OnlineId(12), "Late", 13, scene.live().appearance()?, 16);
    let entrant = SessionId(153);
    fresh.enter(entrant, HOST, presence);
    fresh.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut late)?, pair());
    fresh.floor_for(entrant, &[[1345, 1281], [1345, 1281]]);
    fresh.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut late)?, [glass]);
    fresh.floor_for(entrant, &[[1346, 1281]]);
    fresh.members.get_mut(&entrant).unwrap().position = POSITION;
    fresh.settle_windows(&jobs, 17);
    assert!(delivered(&mut late)?.is_empty());
    fresh.members.get_mut(&entrant).unwrap().position = HOST;
    fresh.visible_floor(entrant, Some(POSITION));
    fresh.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut late)?, pair());
    scene
        .db
        .execute("UPDATE smashed_windows SET glass_y=glass_y+1", [])?;
    assert!(Changes::load(&scene.db, 17).is_err());
    Ok(())
}

/// A denied pair and every duplicate remain private and leave no stored edit.
///
/// # Errors
///
/// Propagates setup, dispatch, delivery and storage errors.
///
/// # Panics
///
/// Fails if unsupported, distant or vetoed reports publish any part of the change.
#[test]
fn window_validation_and_cancellation() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let [smash, glass] = pair();
    let (jobs, rx) = mpsc::channel(1);
    let mut wrong = smash.clone();
    wrong[5] = 1;
    assert!(scene.hub.dispatch(OWNER, &wrong).is_err());
    assert!(scene.hub.dispatch(OWNER, GLASS).is_err());
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] -= 1.0;
    assert!(scene.hub.dispatch(OWNER, &smash).is_err());
    scene.hub.members.get_mut(&OWNER).unwrap().position = HOST;
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(1, |_, edit| {
            assert!(matches!(edit, Edit::None));
            Decision::Cancel
        });
    for _ in 0..2 {
        scene.hub.dispatch(OWNER, &smash)?;
        scene.hub.dispatch(OWNER, &glass)?;
        scene.hub.settle_windows(&jobs, 17);
    }
    assert!(rx.is_empty() && Changes::load(&scene.db, 17)?.is_empty());
    assert!(delivered(&mut peer)?.is_empty());
    TIMELINE.with_borrow(|v| assert!(matches!(v.as_slice(), [Notice::Cancelled(_)])));
    Ok(())
}

/// Rechecks a blocked submission and verifies transaction failure has no partial effect.
///
/// # Errors
///
/// Propagates setup, dispatch, channel, storage and transport errors.
///
/// # Panics
///
/// Fails on stale approval, uncommitted playback or an extra outcome.
#[test]
fn window_rechecks_range_and_rolls_back() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let [smash, glass] = pair();
    let (jobs, mut rx) = mpsc::channel(1);
    let permit = jobs.try_reserve().unwrap();
    scene.hub.dispatch(OWNER, &smash)?;
    scene.hub.dispatch(OWNER, &glass)?;
    scene.hub.settle_windows(&jobs, 17);
    scene.hub.members.get_mut(&OWNER).unwrap().position[2] = 1.0;
    drop(permit);
    scene.hub.settle_windows(&jobs, 17);
    assert!(rx.is_empty());
    scene.hub.dispatch(PEER, &smash)?;
    scene.hub.dispatch(PEER, &glass)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = rx.try_recv()? else {
        panic!("missing peer write")
    };
    scene.db.execute_batch("CREATE TRIGGER broken BEFORE INSERT ON smashed_windows BEGIN SELECT RAISE(ABORT,'write failure'); END;")?;
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert!(scene.hub.windows.is_empty() && Changes::load(&scene.db, 17)?.is_empty());
    assert!(delivered(&mut peer)?.is_empty() && delivered(&mut scene.viewer)?.is_empty());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [Notice::Rejected(_), Notice::Rejected(_)]
        ))
    });
    Ok(())
}

/// Cancels pre-submission work at departure and drains submitted edits at shutdown.
///
/// # Errors
///
/// Propagates setup, dispatch, channel and database errors.
///
/// # Panics
///
/// Fails if a stale generation can still submit a change, or if departure
/// loses the committed state or the original outcome.
#[tokio::test]
async fn window_departure_preserves_only_submitted_work() -> anyhow::Result<()> {
    let (mut scene, _peer) = room()?;
    let [smash, glass] = pair();
    let (jobs, mut rx) = mpsc::channel(1);
    scene.hub.dispatch(OWNER, &smash)?;
    scene.hub.dispatch(OWNER, &glass)?;
    scene.hub.leave(OWNER);
    scene.hub.settle_windows(&jobs, 17);
    assert!(rx.is_empty() && scene.hub.dispatch(OWNER, &smash).is_err());
    scene.hub.dispatch(PEER, &glass)?;
    scene.hub.dispatch(PEER, &smash)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = rx.try_recv()? else {
        panic!("missing submitted change")
    };
    scene.hub.leave(PEER);
    job.run(&mut scene.db);
    scene.hub.drain_windows().await;
    assert!(!Changes::load(&scene.db, 17)?.is_empty());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [
                Notice::Cancelled(Event { session: OWNER, .. }),
                Notice::Left(OWNER),
                Notice::Left(PEER),
                Notice::Applied(Event { session: PEER, .. })
            ]
        ))
    });
    Ok(())
}
