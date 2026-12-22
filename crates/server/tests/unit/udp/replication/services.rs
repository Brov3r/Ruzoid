//! Authenticated routing across nearby, distant and reconnected observers.

use super::*;

/// Real-time updates must include puddles without forcing a climate refresh.
///
/// # Errors
///
/// Propagates an invalid fixture or missing service envelope.
///
/// # Panics
///
/// Fails if the ten-second packet uses the ten-game-minute ID.
#[test]
fn periodic_puddles() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (_, mut viewer) = member(&mut hub, "A", 0, 100.0)?;
    hub.clock(Duration::from_secs(10));
    assert_eq!(&viewer.delivery.rx.try_recv()?.body[..3], &[0x86, 0, 106]);
    assert_eq!(&viewer.delivery.rx.try_recv()?.body[..3], &[0x86, 0, 192]);
    assert!(viewer.delivery.rx.is_empty());
    hub.climate(Duration::from_millis(37_500));
    assert_eq!(&viewer.delivery.rx.try_recv()?.body[..3], &[0x86, 0, 191]);
    assert!(viewer.delivery.rx.is_empty());
    Ok(())
}

/// Revalidates chat edits at the final send boundary, preserving the author.
///
/// # Errors
///
/// Propagates unexpected dispatch or channel errors.
///
/// # Panics
///
/// Fails if a replacement bypasses framing checks or a veto still broadcasts.
#[test]
fn chat_event_edit_and_veto() -> anyhow::Result<()> {
    use crate::events::Decision;
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "A", 0, 100.0)?;
    let (_, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(10, |_, edit| {
            if let Edit::Text(text) = edit {
                match text.as_str() {
                    "x" => **text = "edited".into(),
                    "y" => **text = "<bad>".into(),
                    _ => return Decision::Cancel,
                }
            }
            Decision::Allow
        });
    hub.dispatch(a, b"\x86\x01\x10\0\0\0\x01\0\x01A\0\x01x")?;
    assert_eq!(
        &*bob.delivery.rx.try_recv()?.body,
        social::message(ChatId(1), Kind::Say, "A", "edited")?
    );
    assert!(
        hub.dispatch(a, b"\x86\x01\x10\0\0\0\x01\0\x01A\0\x01y")
            .is_err()
    );
    hub.dispatch(a, b"\x86\x01\x10\0\0\0\x01\0\x01A\0\x01z")?;
    assert!(bob.delivery.rx.is_empty());
    Ok(())
}

/// Rejects an examination beyond the server's horizontal per-axis limit.
///
/// # Errors
///
/// Propagates malformed test characters.
///
/// # Panics
///
/// Fails if the recipient receives a request from beyond two tiles on X.
#[test]
fn inspection_distance() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "A", 0, 100.0)?;
    let (_, bob) = member(&mut hub, "B", 4, 102.5)?;
    assert!(hub.dispatch(a, &[0x86, 0, 35, 0, 0, 0, 4]).is_err());
    assert!(bob.delivery.rx.is_empty());
    Ok(())
}

/// The two real players sent both a gesture and an attached voice cue.
///
/// # Errors
///
/// Propagates rejected samples, missing observations or invalid identities.
///
/// # Panics
///
/// Fails if a recognized event is dropped or attributed to a different player.
#[test]
fn live_shout_and_idle_gesture() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "A", 4, 100.0)?;
    let (_, mut bob) = member(&mut hub, "B", 0, 101.0)?;
    for body in [
        include_bytes!("../../../../../protocol/tests/fixtures/services/87-s1894.bin").as_slice(),
        include_bytes!("../../../../../protocol/tests/fixtures/services/87-s2803.bin").as_slice(),
        include_bytes!("../../../../../protocol/tests/fixtures/services/177-s2803.bin").as_slice(),
        include_bytes!("../../../../../protocol/tests/fixtures/services/177-s2817.bin").as_slice(),
        include_bytes!("../../../../../protocol/tests/fixtures/services/87-s2830.bin").as_slice(),
    ] {
        hub.dispatch(a, body)?;
        let notice = bob.delivery.effects_rx.try_recv()?;
        assert_eq!(&*notice.body, body);
        assert_eq!(notice.subject, Some((OnlineId(4), a)));
    }
    Ok(())
}

/// A burst of visual events cannot evict a roster or clock response.
///
/// # Errors
///
/// Propagates fixture or message validation errors.
///
/// # Panics
///
/// Fails when optional movement traffic consumes the service allowance.
#[test]
fn saturated_effects_preserve_service_capacity() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "A", 0, 111.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 112.0)?;
    for _ in 0..40 {
        hub.dispatch(
            a,
            include_bytes!("../../../../../protocol/tests/fixtures/services/87-n6183.bin"),
        )?;
    }
    hub.dispatch(b, &[0x86, 0, 187])?;
    assert_eq!(&bob.delivery.rx.try_recv()?.body[..3], &[0x86, 0, 187]);
    Ok(())
}
use protocol::{
    character::{self, Benefits, Definitions},
    connected::Appearance,
    create::CreatePlayer,
};

/// Registers a survivor under `name` and `id` at tile `x` in `hub`.
///
/// Returns a fresh session generation and the receiving viewer.
///
/// # Errors
///
/// Propagates incompatible sanitized saves or missing visual data.
fn member(
    hub: &mut Hub,
    name: &str,
    id: i16,
    x: f32,
) -> anyhow::Result<(SessionId, super::super::Viewer)> {
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    request.worn.clear();
    let mut definitions = Definitions::default();
    definitions
        .professions
        .insert(request.profession.to_owned(), Benefits::default());
    let position = [x, 100.0, 0.0];
    let bytes = character::initial(&request, position, &definitions)?;
    let (presence, viewer) = Presence::pair(
        OnlineId(id),
        name,
        13,
        Appearance::from_character(&bytes, &definitions)?,
        8,
    );
    let session = SessionId(u64::try_from(id)? + 100);
    hub.enter(session, position, presence);
    Ok((session, viewer))
}

/// Confirms public distance limits, no self-echo and canonical authorship.
///
/// # Errors
///
/// Propagates fixture, message or delivery errors.
///
/// # Panics
///
/// Fails on spoofed authors, duplicate broadcasts or incorrect boundaries.
#[test]
fn public_channels() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "A", 0, 100.0)?;
    let (_, mut bob) = member(&mut hub, "B", 4, 130.0)?;
    let (_, mut chris) = member(&mut hub, "C", 8, 160.0)?;
    assert!(
        hub.dispatch(a, b"\x86\x01\x10\0\0\0\x01\0\x01B\0\x01x")
            .is_err()
    );
    hub.dispatch(a, b"\x86\x01\x10\0\0\0\x01\0\x01A\0\x01x")?;
    assert!(bob.delivery.rx.is_empty());
    hub.dispatch(a, b"\x86\x01\x10\0\0\0\x02\0\x01A\0\x01x")?;
    assert_eq!(
        &*bob.delivery.rx.try_recv()?.body,
        social::message(ChatId(2), Kind::Shout, "A", "x")?
    );
    assert!(chris.delivery.rx.is_empty());
    hub.dispatch(a, b"\x86\x01\x10\0\0\0\0\0\x01A\0\x01x\0")?;
    assert_eq!(bob.delivery.rx.len(), 1);
    assert_eq!(chris.delivery.rx.len(), 1);
    assert!(alice.delivery.rx.try_recv().is_err());
    assert!(
        hub.dispatch(a, b"\x86\x01\x10\0\0\0\0\0\x01A\0\x01x\0")
            .is_err()
    );
    assert!(chris.delivery.rx.try_recv().is_ok());
    Ok(())
}

/// Binds each whisper to two live sessions and retires it on departure.
///
/// # Errors
///
/// Propagates fixture, private channel or delivery errors.
///
/// # Panics
///
/// Fails on an unauthorized channel member or a stale recipient.
#[test]
fn private_membership() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let (c, chris) = member(&mut hub, "C", 8, 102.0)?;
    hub.dispatch(a, b"\x86\x01\x12\0\x01A\0\x01B")?;
    let join = social::join(ChatId(6), Kind::Whisper, Some(("A", "B")))?;
    assert_eq!(&*alice.delivery.rx.try_recv()?.body, join);
    assert_eq!(&*bob.delivery.rx.try_recv()?.body, join);
    // Both N5504 and N5506 activate tab zero immediately after the private join.
    for participant in [&mut alice, &mut bob] {
        let tab = participant.delivery.rx.try_recv()?;
        assert_eq!(&*tab.body, [0x86, 1, 19, 0, 0]);
        assert!(matches!(tab.mode, Mode::Reliable));
    }
    assert!(
        hub.dispatch(c, b"\x86\x01\x10\0\0\0\x06\0\x01C\0\x01x")
            .is_err()
    );
    let msg = b"\x86\x01\x10\0\0\0\x06\0\x01A\0\x01x";
    hub.dispatch(a, msg)?;
    assert_eq!(
        &*bob.delivery.rx.try_recv()?.body,
        social::message(ChatId(6), Kind::Whisper, "A", "x")?
    );
    assert!(chris.delivery.rx.is_empty());
    hub.leave(b);
    assert!(hub.dispatch(a, msg).is_err());
    Ok(())
}

/// Matches one consent to the same nearby request and no other.
///
/// # Errors
///
/// Propagates fixture, validation or delivery failures.
///
/// # Panics
///
/// Fails on replay, a remote recipient or unresolved local sender identity.
#[test]
fn medical_consent() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let (c, _chris) = member(&mut hub, "C", 8, 110.0)?;
    let ask = [0x86, 0, 35, 0, 0, 0, 4];
    let consent = [0x86, 0, 36, 0, 0, 0, 0];
    assert!(hub.dispatch(b, &consent).is_err());
    assert!(hub.dispatch(c, &ask).is_err());
    hub.dispatch(a, &ask)?;
    assert_eq!(&*bob.delivery.rx.try_recv()?.body, ask);
    hub.dispatch(b, &consent)?;
    assert_eq!(
        &*alice.delivery.rx.try_recv()?.body,
        [0x86, 0, 36, 0, 4, 0, 0]
    );
    assert!(hub.dispatch(b, &consent).is_err());
    Ok(())
}

/// Verifies the tick's authoritative position, roster and periodic clock.
///
/// # Errors
///
/// Propagates fixture, decoding or delivery failures.
///
/// # Panics
///
/// Fails on mirrored or spoofed state, incorrect list membership or clock drift.
#[test]
fn state_and_clock() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "A", 0, 111.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 112.0)?;
    let event = include_bytes!("../../../../../protocol/tests/fixtures/services/87-n6183.bin");
    assert!(hub.dispatch(b, event).is_err());
    hub.dispatch(a, event)?;
    assert!(alice.delivery.rx.is_empty());
    let notice = bob.delivery.effects_rx.try_recv()?;
    assert_eq!(notice.subject, Some((OnlineId(0), a)));
    assert_eq!(
        Transition::decode(&notice.body)?.position,
        [111.0, 100.0, 0.0]
    );
    hub.dispatch(a, &[0x86, 0, 187])?;
    hub.dispatch(a, &[0x86, 0, 187])?;
    let list = alice.delivery.rx.try_recv()?;
    let entries = protocol::services::players(&list.body)?;
    assert_eq!(
        entries.iter().map(|p| p.account).collect::<Vec<_>>(),
        ["A", "B"]
    );
    assert!(alice.delivery.rx.is_empty());
    hub.clock(Duration::from_secs(225));
    assert_eq!(Clock::decode(&bob.delivery.rx.try_recv()?.body)?.hour, 10.0);
    assert_eq!(alice.delivery.rx.len(), 2);
    Ok(())
}
