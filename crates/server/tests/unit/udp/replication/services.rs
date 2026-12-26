//! Authenticated routing across nearby, distant and reconnected observers.

#[path = "services/commands.rs"]
mod commands;

#[path = "services/authors.rs"]
mod authors_tests;

#[path = "services/symbols.rs"]
mod symbol_tests;

#[path = "services/grid.rs"]
mod grid_tests;

#[path = "services/hotbar.rs"]
mod hotbar_tests;

#[path = "services/trading.rs"]
mod trading;

#[path = "services/survivors.rs"]
mod survivors;

#[path = "services/status.rs"]
mod status_tests;

#[path = "services/shove.rs"]
mod shove;

#[path = "services/fitness_rest.rs"]
mod fitness_rest;

#[path = "services/safety.rs"]
mod safety_tests;

#[path = "services/sedan.rs"]
mod sedan_tests;

#[path = "services/vehicles.rs"]
mod vehicles;

#[path = "services/membership.rs"]
mod membership;

use super::*;

/// Borrows the indicated sanitized test `sample` from the stock client.
macro_rules! stock {
    ($sample:literal) => {
        include_bytes!(concat!(
            "../../../../../protocol/tests/fixtures/services/",
            $sample,
            ".bin"
        ))
        .as_slice()
    };
}

/// Checks that voice route skew from movement cannot move an actor's audio origin.
///
/// # Errors
///
/// Propagates setup, routing or delivery failures.
///
/// # Panics
///
/// Fails if a stale route moves the voice origin or a distant claim is accepted.
#[test]
fn skewed_voice_route() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "A", 0, 100.0)?;
    let (_, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let body = stock!("297-v1460");
    hub.dispatch(a, body)?;
    assert_eq!(
        &*bob.delivery.effects_rx.try_recv()?.body,
        social::Routing::proximity([100, 100])?.encode(OnlineId(0))?
    );
    for (offset, byte) in [(23, 104), (3, 1), (15, 101), (11, 1)] {
        let mut bad = body.to_vec();
        bad[offset] = byte;
        assert!(hub.dispatch(a, &bad).is_err());
    }
    assert!(bob.delivery.effects_rx.is_empty());
    Ok(())
}

/// Validates the V gesture and attached cues using the admitted generation.
///
/// # Errors
///
/// Propagates invalid admission, dispatch or missing delivery.
///
/// # Panics
///
/// Fails if a forged report or unsupported playback variant reaches an observer.
#[test]
fn carton_cues_and_wave() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    for body in [
        stock!("87-v2040"),
        stock!("87-v2041"),
        stock!("87-v2050"),
        stock!("177-v78"),
        stock!("177-v96"),
        stock!("177-v144"),
        stock!("177-v156"),
        stock!("177-v224"),
        stock!("177-v354"),
        stock!("177-v2262"),
        stock!("177-v2296"),
    ] {
        assert!(hub.dispatch(b, body).is_err());
        hub.dispatch(a, body)?;
        assert_eq!(&*bob.delivery.effects_rx.try_recv()?.body, body);
    }
    let mut spoof = stock!("177-v2262").to_vec();
    spoof.pop();
    spoof.extend([8, 1]);
    assert!(hub.dispatch(a, &spoof).is_err());
    assert!(bob.delivery.effects_rx.is_empty());
    Ok(())
}

/// Relays the solo shove cue only for its owner and visible generation.
///
/// # Errors
///
/// Propagates fixture admission, dispatch or delivery errors.
///
/// # Panics
///
/// Fails on spoofing, self-echo, wrong generation, a remote leak or a policy bypass.
#[test]
fn solo_shove_sound() -> anyhow::Result<()> {
    use crate::events::Decision;
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "A", 4, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 8, 101.0)?;
    let (_, far) = member(&mut hub, "C", 12, 1000.0)?;
    let body = stock!("177-solo-shove");
    assert!(hub.dispatch(b, body).is_err());
    assert!(alice.delivery.effects_rx.is_empty());
    hub.dispatch(a, body)?;
    let heard = bob.delivery.effects_rx.try_recv()?;
    assert_eq!(heard.subject, Some((OnlineId(4), a)));
    assert_eq!(&*heard.body, body);
    assert!(matches!(heard.mode, Mode::Reliable));
    assert!(alice.delivery.effects_rx.is_empty() && far.delivery.effects_rx.is_empty());
    let events = Arc::get_mut(&mut hub.events).unwrap();
    events.before(0, |event, edit| {
        assert_eq!(event.action, Action::Sound);
        assert!(matches!(edit, Edit::None));
        Decision::Cancel
    });
    hub.dispatch(a, body)?;
    assert!(bob.delivery.effects_rx.is_empty());
    Ok(())
}

/// A stock shout authorizes only the paired noise and never a remote source.
///
/// # Errors
///
/// Propagates admission, dispatch or observation failures.
///
/// # Panics
///
/// Fails if noise reaches a distant listener or a repeated packet clones the effect.
#[test]
fn paired_shout() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let (_, mut far) = member(&mut hub, "Far", 5, 131.0)?;
    let noise = stock!("180-v2107");
    let cue = stock!("177-v2107");
    assert!(hub.dispatch(b, noise).is_err());
    assert!(hub.dispatch(b, cue).is_err());
    let mut remote = noise.to_vec();
    remote[6] = 105;
    assert!(hub.dispatch(a, &remote).is_err());
    hub.dispatch(a, noise)?;
    assert!(bob.delivery.effects_rx.is_empty());
    hub.dispatch(a, cue)?;
    assert_eq!(&*bob.delivery.effects_rx.try_recv()?.body, noise);
    assert_eq!(&*bob.delivery.effects_rx.try_recv()?.body, cue);
    assert_eq!(&*far.delivery.effects_rx.try_recv()?.body, cue);
    assert!(hub.dispatch(a, cue).is_err());
    assert!(bob.delivery.effects_rx.is_empty());
    assert!(far.delivery.effects_rx.is_empty());
    Ok(())
}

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
    hub.climate(Duration::from_millis(37_500), 7);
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

/// Standalone playback uses the sound tile, current visibility and a separate quota.
///
/// # Errors
///
/// Propagates fixture, member registration, cue validation or delivery failures.
///
/// # Panics
///
/// Fails on self-echo, wrong generation, duplicate output or incorrect range checks.
#[test]
fn window_sound_relevance() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "A", 0, 100.5)?;
    let (_, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let (c, mut edge) = member(&mut hub, "C", 8, 171.0)?;
    let (d, far) = member(&mut hub, "D", 12, 171.5)?;
    let (_, hidden) = member(&mut hub, "E", 16, 166.0)?;
    for session in [c, d] {
        let listener = hub.members.get_mut(&session).unwrap();
        listener.width = 20;
        let changes = hub.index.upsert(session, listener.position, listener.width);
        hub.notify(changes);
        assert!(hub.index.visible(session, a));
    }

    let cue = PlayWorldSound {
        position: [101, 99, 0],
        name: "SmashWindow",
    };
    let body = cue.encode()?;
    hub.dispatch(a, &body)?;
    let heard = bob.delivery.effects_rx.try_recv()?;
    assert_eq!(heard.subject, Some((OnlineId(0), a)));
    assert!(matches!(heard.mode, Mode::Reliable));
    assert_eq!(PlayWorldSound::decode(&heard.body)?, cue);
    assert!(Arc::ptr_eq(
        &heard.body,
        &edge.delivery.effects_rx.try_recv()?.body
    ));
    for viewer in [&alice, &bob, &edge, &far, &hidden] {
        assert!(viewer.delivery.effects_rx.is_empty());
        assert!(viewer.delivery.rx.is_empty());
    }
    hub.dispatch(a, &body)?;
    assert!(hub.dispatch(a, &body).is_err());
    assert_eq!(bob.delivery.effects_rx.len(), 1);
    hub.leave(a);
    assert!(hub.dispatch(a, &body).is_err());
    Ok(())
}

/// Only validated tile sounds reach the policy and each veto produces one outcome.
///
/// # Errors
///
/// Propagates setup failures or an unexpected rejection of a valid request.
///
/// # Panics
///
/// Fails if a forged cue reaches handlers, a veto leaks audio or a decision repeats.
#[test]
fn window_sound_policy() -> anyhow::Result<()> {
    use crate::events::Decision;
    use std::sync::atomic::AtomicUsize;

    /// Counts cancellation callbacks for this test's private event manager.
    static CANCELLED: AtomicUsize = AtomicUsize::new(0);
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "A", 0, 100.0)?;
    let (_, bob) = member(&mut hub, "B", 4, 101.0)?;
    let events = Arc::get_mut(&mut hub.events).unwrap();
    events.before(0, |event, edit| {
        assert_eq!(event.action, Action::Sound);
        assert!(matches!(edit, Edit::None));
        Decision::Cancel
    });
    events.observe(|notice| {
        assert!(matches!(notice, Outcome::Cancelled(_)));
        CANCELLED.fetch_add(1, Ordering::Relaxed);
    });
    let cue = PlayWorldSound {
        position: [100, 100, 0],
        name: "SmashWindow",
    };
    let mut indexed = cue.encode()?;
    indexed[25..].copy_from_slice(&0_i32.to_be_bytes());
    for invalid in [
        PlayWorldSound {
            name: "VehicleWindowSmash",
            ..cue
        }
        .encode()?,
        PlayWorldSound {
            position: [102, 100, 0],
            ..cue
        }
        .encode()?,
        PlayWorldSound {
            position: [100, 98, 0],
            ..cue
        }
        .encode()?,
        PlayWorldSound {
            position: [100, 100, 1],
            ..cue
        }
        .encode()?,
        indexed,
    ] {
        hub.members.get_mut(&a).unwrap().mailbox.tile_sounds = Rate::default();
        assert!(hub.dispatch(a, &invalid).is_err());
    }
    assert_eq!(CANCELLED.load(Ordering::Relaxed), 0);
    hub.dispatch(a, &cue.encode()?)?;
    assert_eq!(CANCELLED.load(Ordering::Relaxed), 1);
    assert!(bob.delivery.effects_rx.is_empty());
    assert!(bob.delivery.rx.is_empty());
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
    let (mut presence, viewer) = Presence::pair(
        OnlineId(id),
        name,
        13,
        Appearance::from_character(&bytes, &definitions)?,
        8,
    );
    let session = SessionId(u64::try_from(id)? + 100);
    presence.inventory = Some((
        world::simulation::PlayerId(i64::from(id) + 1),
        character::Inventory::from_character(&bytes, &definitions)?,
    ));
    hub.enter(session, position, presence);
    Ok((session, viewer))
}

/// A saturated owner queue must never deliver only the clothing half of a correction.
///
/// # Errors
///
/// Propagates fixture setup and failure to reserve all but one service slot.
///
/// # Panics
///
/// Fails if a correction bypasses capacity or a malformed report gets a reply.
#[test]
fn correction_backpressure() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "Alice", 4, 100.0)?;
    let tx = hub.members[&a].mailbox.tx.clone();
    let held = tx
        .try_reserve_many(tx.max_capacity() - 1)
        .map_err(|_| Error::Length)?;
    let foreign = include_bytes!("../../../../../protocol/tests/fixtures/equipment/clothing.bin");
    assert!(matches!(hub.dispatch(a, foreign), Err(Error::Length)));
    assert!(alice.delivery.rx.is_empty());
    drop(held);
    assert!(hub.dispatch(a, &foreign[..foreign.len() - 1]).is_err());
    assert!(hub.dispatch(a, &[0x86, 0, 18, 0, 4, 0, 0]).is_err());
    assert!(alice.delivery.rx.is_empty());
    hub.dispatch(a, foreign)?;
    assert_eq!(alice.delivery.rx.len(), 2);
    Ok(())
}

/// Checks a model refresh against the visual from the original editor fixture.
///
/// # Errors
///
/// Propagates setup, encoding and observer delivery failures.
///
/// # Panics
///
/// Fails on an incorrect subject, owner echo, stale delivery or excess refresh.
#[test]
fn human_refresh() -> anyhow::Result<()> {
    use protocol::equipment::{Actor, Packet, Source};
    let mut hub = Hub::default();
    let (owner, alice) = member(&mut hub, "Alice", 4, 100.0)?;
    let (_, mut bob) = member(&mut hub, "Bob", 0, 101.0)?;
    let (_, distant) = member(&mut hub, "Carol", 8, 900.0)?;
    let visual = CreatePlayer::decode(include_bytes!(
        "../../../../../protocol/tests/fixtures/create-player.bin"
    ))?
    .visual;
    let report = Packet::HumanVisual {
        actor: Actor::Primary,
        visual,
    }
    .encode()?;
    hub.dispatch(owner, &report)?;
    let refresh = bob.delivery.effects_rx.try_recv()?;
    assert_eq!(refresh.subject, Some((OnlineId(4), owner)));
    assert!(matches!(refresh.mode, Mode::Reliable));
    assert!(
        Packet::decode(&refresh.body, Source::Server)?
            == Packet::HumanVisual {
                actor: Actor::Online(OnlineId(4)),
                visual
            }
    );
    assert!(alice.delivery.effects_rx.is_empty());
    assert!(distant.delivery.effects_rx.is_empty());
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |event, edit| {
            assert_eq!(event.action, Action::Appearance);
            assert!(matches!(edit, Edit::None));
            crate::events::Decision::Cancel
        });
    hub.dispatch(owner, &report)?;
    assert!(hub.dispatch(owner, &report).is_err());
    hub.leave(owner);
    assert!(hub.dispatch(owner, &report).is_err());
    assert!(bob.delivery.effects_rx.is_empty());
    Ok(())
}

/// A separate survivor's captured visual and a non-primary slot have no authority.
///
/// # Errors
///
/// Propagates member setup or invalid saved character data.
///
/// # Panics
///
/// Fails if a foreign report changes a save, reaches policy or escapes the owner.
#[test]
fn reject_foreign_visual() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (owner, _) = member(&mut hub, "Alice", 4, 100.0)?;
    let (_, bob) = member(&mut hub, "Bob", 0, 101.0)?;
    let saved = |hub: &Hub| {
        hub.members[&owner]
            .inventory
            .as_ref()
            .unwrap()
            .1
            .to_character()
    };
    let before = saved(&hub)?;
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |_, _| panic!("unvalidated visual"));
    for body in [
        include_bytes!("../../../../../protocol/tests/fixtures/equipment/human.bin").as_slice(),
        include_bytes!("../../../../../protocol/tests/fixtures/equipment/human-remote.bin")
            .as_slice(),
    ] {
        assert!(hub.dispatch(owner, body).is_err());
    }
    assert_eq!(before, saved(&hub)?);
    assert!(bob.delivery.effects_rx.is_empty());
    Ok(())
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

/// Missing global tables return false to the requester without allowing uploads.
///
/// # Errors
///
/// Propagates setup, lookup and private delivery failures.
///
/// # Panics
///
/// Fails on unwanted disclosure, table creation or an incorrect presence flag.
#[test]
fn missing_global_table() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (sender, mut viewer) = member(&mut hub, "Reader", 4, 101.0)?;
    let (_, observer) = member(&mut hub, "Other", 8, 102.0)?;
    assert!(
        hub.dispatch(sender, b"\x86\0\x93\0\x03Key\x01\0\0\0\0")
            .is_err()
    );
    assert!(hub.dispatch(sender, b"\x86\0\x94\0\x03Ke").is_err());
    assert!(hub.dispatch(sender, b"\x86\0\x94\0\x03Key\0").is_err());
    assert!(hub.dispatch(sender, b"\x86\0\x94\0\0").is_err());
    let request = b"\x86\0\x94\0\x03Key";
    hub.dispatch(sender, request)?;
    let reply = viewer.delivery.rx.try_recv()?;
    assert_eq!(&*reply.body, b"\x86\0\x93\0\x03Key\0");
    assert_eq!(reply.mode, Mode::Reliable);
    assert!(hub.dispatch(sender, request).is_err());
    assert!(viewer.delivery.rx.is_empty() && observer.delivery.rx.is_empty());
    hub.leave(sender);
    assert!(hub.dispatch(sender, request).is_err());
    Ok(())
}

/// Verifies speech color policy order, normalized components and cache invalidation.
///
/// # Errors
///
/// Propagates setup, routing, introduction and delivery failures.
///
/// # Panics
///
/// Fails on an invalid edit, duplicate or unapproved delivery, or stale public color.
#[test]
fn session_speech_color() -> anyhow::Result<()> {
    use crate::events::Decision;
    for scenario in ["normal", "edit", "cancel", "invalid"] {
        let mut hub = Hub::default();
        let events = Arc::get_mut(&mut hub.events).unwrap();
        if scenario == "edit" {
            events.before(2, |_, edit| {
                if let Edit::SpeechColor(rgb) = edit {
                    rgb[0] *= 0.5;
                }
                Decision::Allow
            });
            events.before(1, |_, edit| {
                if let Edit::SpeechColor(rgb) = edit {
                    rgb[0] = 0.5;
                }
                Decision::Allow
            });
        } else if scenario == "invalid" {
            events.before(1, |_, edit| {
                if let Edit::SpeechColor(rgb) = edit {
                    rgb[1] = f32::NAN;
                }
                Decision::Allow
            });
        } else if scenario == "cancel" {
            events.before(1, |_, _| Decision::Cancel);
        }
        let (sender, owner) = member(&mut hub, "Reader", 4, 101.0)?;
        let (_, mut receiver) = member(&mut hub, "Third", 8, 102.0)?;
        let original = hub
            .members
            .get_mut(&sender)
            .unwrap()
            .show(sender)?
            .intro
            .unwrap();
        let request = b"\x86\0\xd5\0\0\x3f\x80\0\0\x3f\0\0\0\0\0\0\0";
        let mut forged = *request;
        forged[4] = 1;
        assert!(hub.dispatch(sender, &forged).is_err());
        let mut outside = *request;
        outside[5] = 0x40;
        assert!(hub.dispatch(sender, &outside).is_err());
        assert_eq!(
            hub.dispatch(sender, request).is_err(),
            scenario == "invalid"
        );
        let changed = hub
            .members
            .get_mut(&sender)
            .unwrap()
            .show(sender)?
            .intro
            .unwrap();
        if matches!(scenario, "edit" | "normal") {
            let mut expected = *request;
            expected[4] = 4;
            if scenario == "edit" {
                expected[5] = 0x3e;
            }
            let notice = receiver.delivery.rx.try_recv()?;
            assert_eq!(notice.subject, Some((OnlineId(4), sender)));
            assert_eq!(&*notice.body, expected);
            assert_eq!(
                &changed[changed.len() - 31..changed.len() - 19],
                &expected[5..]
            );
            if scenario == "normal" {
                hub.dispatch(sender, request)?;
            }
        } else {
            assert!(Arc::ptr_eq(&original, &changed));
        }
        assert!(owner.delivery.rx.is_empty() && receiver.delivery.rx.is_empty());
        hub.leave(sender);
        assert!(hub.dispatch(sender, request).is_err());
    }
    Ok(())
}

/// A failed whisper lookup is private and a disconnect retires the surviving grant once.
///
/// # Errors
///
/// Propagates setup, routing and reply delivery errors.
///
/// # Panics
///
/// Fails on spoofed authorship, leaked names, leaked membership or duplicate departures.
#[test]
fn whisper_absence_and_departure() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let (_, observer) = member(&mut hub, "C", 8, 102.0)?;
    assert!(hub.dispatch(a, b"\x86\x01\x12\0\x01B\0\x01X").is_err());
    hub.dispatch(a, b"\x86\x01\x12\0\x01A\0\x01X")?;
    let missing = alice.delivery.rx.try_recv()?;
    assert_eq!(&*missing.body, b"\x86\x01\x16\0\x01X");
    assert!(matches!(missing.mode, Mode::Reliable));
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    assert!(hub.members[&a].mailbox.private.is_empty());
    hub.dispatch(a, b"\x86\x01\x12\0\x01A\0\x01B")?;
    for who in [&mut alice, &mut bob] {
        assert_eq!(
            &*who.delivery.rx.try_recv()?.body,
            social::join(ChatId(6), Kind::Whisper, Some(("A", "B")))?
        );
        assert_eq!(&*who.delivery.rx.try_recv()?.body, &**MAIN_TAB);
    }
    hub.leave(b);
    hub.leave(b);
    assert_eq!(
        &*alice.delivery.rx.try_recv()?.body,
        b"\x86\x01\x0f\0\0\0\x06\0\0\0\x01"
    );
    assert!(hub.members[&a].mailbox.private.is_empty());
    assert!(
        alice.delivery.rx.is_empty()
            && bob.delivery.rx.is_empty()
            && observer.delivery.rx.is_empty()
    );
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

/// Replays the authenticated V1557 request and its application-level duplicate.
///
/// # Errors
///
/// Propagates an unexpected actor admission or first request rejection.
///
/// # Panics
///
/// Fails on owner substitution, speculative success or duplicate approval.
#[test]
fn yard_founder() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (owner, mut viewer) = member(&mut hub, "ForestOwner", 0, 100.0)?;
    let (other, _peer) = member(&mut hub, "Observer", 4, 100.0)?;
    let request = include_bytes!("../../../../../protocol/tests/fixtures/social-faction-v1557.bin");
    assert!(hub.dispatch(other, request).is_err());
    hub.dispatch(owner, request)?;
    assert!(hub.dispatch(owner, request).is_err());
    assert!(viewer.delivery.rx.try_recv().is_err());
    Ok(())
}

/// Builds a world with the two accounts used by the faction tests.
///
/// # Errors
///
/// Propagates schema, account and directory initialization failures.
fn faction_world() -> anyhow::Result<(rusqlite::Connection, Hub)> {
    let db = rusqlite::Connection::open_in_memory()?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
      CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
      INSERT INTO players VALUES(1,'ForestOwner'), (5,'Other');
      CREATE TABLE characters(player_id INTEGER,reset_id INTEGER,slot INTEGER);
      INSERT INTO characters VALUES(1,17,0),(5,17,0);",
    )?;
    let hub = Hub {
        factions: factions::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    Ok((db, hub))
}

/// Commits one approved name and checks durable owner-only channel access.
///
/// # Errors
///
/// Propagates setup, delivery, storage and request failures.
///
/// # Panics
///
/// Fails on premature delivery, duplicate membership or cross-world access.
#[test]
fn faction_persistence_and_channels() -> anyhow::Result<()> {
    use crate::{events::Decision, udp::auth::Work};
    let (db, mut hub) = faction_world()?;
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |event, edit| {
            if event.action == Action::CreateFaction
                && let Edit::Text(title) = edit
            {
                **title = "Spruce".to_owned();
            }
            Decision::Allow
        });
    let (owner, mut viewer) = member(&mut hub, "ForestOwner", 0, 100.0)?;
    let (other, mut peer) = member(&mut hub, "Other", 4, 100.0)?;
    let request = include_bytes!("../../../../../protocol/tests/fixtures/social-faction-v1557.bin");
    hub.dispatch(owner, request)?;
    let (tx, mut rx) = mpsc::channel(1);
    hub.settle_factions(&tx, 17);
    let Work::Faction(job) = rx.try_recv()? else {
        panic!("missing creation")
    };
    assert!(viewer.delivery.rx.is_empty());
    job.run(&db);
    hub.settle_factions(&tx, 17);
    let snapshot = social::faction("Spruce", "ForestOwner", &[], None)?;
    assert_eq!(
        &*viewer.delivery.rx.try_recv()?.body,
        social::join(ChatId(6), Kind::Faction, None)?
    );
    assert_eq!(&*viewer.delivery.rx.try_recv()?.body, &**MAIN_TAB);
    assert_eq!(&*viewer.delivery.rx.try_recv()?.body, snapshot);
    assert_eq!(&*peer.delivery.rx.try_recv()?.body, snapshot);
    assert!(peer.delivery.rx.is_empty());
    assert_eq!(hub.members[&other].mailbox.kind(ChatId(6)), None);
    assert!(hub.dispatch(owner, request).is_err());
    let duplicate = b"\x86\x00\xfc\x00\x06spruce\x00\x05Other";
    assert!(hub.dispatch(other, duplicate).is_err());
    let mut restarted = Hub {
        factions: factions::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    let (id, back) = member(&mut restarted, "ForestOwner", 0, 100.0)?;
    restarted.settle_factions(&tx, 17);
    assert_eq!(back.delivery.rx.len(), 3);
    assert!(restarted.dispatch(id, request).is_err());
    assert!(matches!(
        restarted.members[&id].mailbox.kind(ChatId(6)),
        Some(Kind::Faction)
    ));
    let mut reset = Hub {
        factions: factions::Directory::load(&db, 18)?,
        ..Hub::default()
    };
    let (_, fresh) = member(&mut reset, "ForestOwner", 0, 100.0)?;
    reset.settle_factions(&tx, 18);
    assert!(fresh.delivery.rx.is_empty());
    Ok(())
}

/// Exercises veto, invalid replacement, departure and write failure without publication.
///
/// # Errors
///
/// Propagates unexpected setup or queue errors.
///
/// # Panics
///
/// Fails if a denied proposal writes, reaches a client or publishes two outcomes.
#[test]
fn faction_rejection_and_departure() -> anyhow::Result<()> {
    use crate::{events::Decision, udp::auth::Work};
    thread_local! {
        /// Ordered immutable creation outcomes for the current test worker.
        static RESULTS:std::cell::RefCell<Vec<Outcome>>=const{std::cell::RefCell::new(Vec::new())};
    }
    for case in 0..4 {
        let (db, mut hub) = faction_world()?;
        let (id, viewer) = member(&mut hub, "ForestOwner", 0, 100.0)?;
        let manager = Arc::get_mut(&mut hub.events).unwrap();
        RESULTS.with_borrow_mut(Vec::clear);
        manager.observe(|notice| {
            if !matches!(notice, Outcome::Left(_)) {
                RESULTS.with_borrow_mut(|v| v.push(notice))
            }
        });
        match case {
            0 => manager.before(0, |_, _| Decision::Cancel),
            1 => manager.before(0, |_, edit| {
                if let Edit::Text(title) = edit {
                    **title = "<x>".to_owned();
                }
                Decision::Allow
            }),
            _ => {}
        }
        let request =
            include_bytes!("../../../../../protocol/tests/fixtures/social-faction-v1557.bin");
        assert_eq!(hub.dispatch(id, request).is_err(), case == 1);
        if case == 2 {
            hub.leave(id);
        }
        let (tx, mut rx) = mpsc::channel(1);
        hub.settle_factions(&tx, 17);
        if case == 3 {
            db.execute_batch("CREATE TRIGGER stop BEFORE INSERT ON factions BEGIN SELECT RAISE(ABORT,'full'); END;")?;
            let Work::Faction(job) = rx.try_recv()? else {
                panic!("missing creation")
            };
            job.run(&db);
            hub.settle_factions(&tx, 17);
        }
        assert!(rx.is_empty() && viewer.delivery.rx.is_empty());
        assert_eq!(
            db.query_row("SELECT count(*) FROM factions", [], |row| row
                .get::<_, i64>(0))?,
            0
        );
        let event = Event {
            session: id,
            action: Action::CreateFaction,
        };
        let expected = if case == 0 || case == 2 {
            Outcome::Cancelled(event)
        } else {
            Outcome::Rejected(event)
        };
        RESULTS.with_borrow(|v| assert_eq!(v.as_slice(), [expected]));
    }
    Ok(())
}

/// A live primary slot cannot be replaced by a cooperative spawn request.
///
/// # Errors
///
/// Propagates setup, routing or private reply failures.
///
/// # Panics
///
/// Fails on an unauthorized spawn, a replay to a third party or acceptance after departure.
#[test]
fn occupied_cooperative_request() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.)?;
    let (_, bob) = member(&mut hub, "Bob", 8, 101.)?;
    let body = include_bytes!("../../../../../protocol/tests/fixtures/cooperative/connect.bin");
    hub.dispatch(a, body)?;
    let notice = alice.delivery.rx.try_recv()?;
    assert_eq!(&notice.body[..5], &[0x86, 0, 9, 0, 0]);
    assert!(matches!(notice.mode, Mode::Reliable) && notice.subject.is_none());
    assert_eq!(hub.members[&a].position, [100., 100., 0.]);
    assert_eq!(hub.members[&a].username.as_ref(), "Alice");
    assert!(bob.delivery.rx.is_empty());
    hub.leave(a);
    assert!(hub.dispatch(a, body).is_err());
    Ok(())
}

/// Rebinds M9890 to a known removed pane at an eastward crossing with `ordinal`.
///
/// # Panics
///
/// Requires the captured positioning block and world object offsets.
fn climb_entry(ordinal: i16) -> Vec<u8> {
    let mut body = stock!("87-m9890").to_vec();
    body[3..7].copy_from_slice(&405.5_f32.to_be_bytes());
    body[7..11].copy_from_slice(&9649.5_f32.to_be_bytes());
    for (offset, n) in [
        (75, 405_i32),
        (79, 9649),
        (83, 406),
        (87, 9649),
        (92, 406),
        (96, 9649),
        (107, 406),
        (111, 9649),
    ] {
        body[offset..offset + 4].copy_from_slice(&n.to_be_bytes());
    }
    body[105..107].copy_from_slice(&ordinal.to_be_bytes());
    body
}

/// A state entry permits one directed crossing and cannot authorize other geometry.
///
/// # Errors
///
/// Propagates fixture setup, admission and validated state errors.
///
/// # Panics
///
/// Fails on duplicated decisions, incorrect object matching or surviving vetoes.
#[test]
fn climb_one_edge_per_generation() -> anyhow::Result<()> {
    use crate::events::Decision;
    thread_local! {
        /// Approved and cancelled observations for this test worker.
        static COUNTS:std::cell::Cell<(usize,usize)>=const {std::cell::Cell::new((0,0))};
    }
    for veto in [false, true] {
        COUNTS.set((0, 0));
        let mut hub = Hub::default();
        hub.windows.mapped = true;
        let (who, _viewer) = member(&mut hub, "Climber", 0, 405.5)?;
        let from = [405.5, 9649.5, 0.];
        let to = [406.5, 9649.5, 0.];
        hub.members.get_mut(&who).unwrap().position = from;
        let events = Arc::get_mut(&mut hub.events).unwrap();
        if veto {
            events.before(0, |event, edit| {
                assert!(matches!(
                    event.action,
                    Action::AllowClimb {
                        window: Some(1),
                        ..
                    }
                ));
                assert!(matches!(edit, Edit::None));
                Decision::Cancel
            });
        }
        events.observe(|outcome| {
            let (ok, veto) = COUNTS.get();
            match outcome {
                Outcome::Applied(_) => COUNTS.set((ok + 1, veto)),
                Outcome::Cancelled(_) => COUNTS.set((ok, veto + 1)),
                _ => (),
            }
        });
        assert!(!hub.clear_step(who, from, to));
        assert!(hub.dispatch(who, &climb_entry(2)).is_err());
        assert!(hub.dispatch(SessionId(500), &climb_entry(1)).is_err());
        assert_eq!(COUNTS.get(), (0, 0));
        hub.dispatch(who, &climb_entry(1))?;
        hub.dispatch(who, &climb_entry(1))?;
        assert_eq!(hub.clear_step(who, from, to), !veto);
        assert!(!hub.clear_step(who, from, to));
        assert!(!hub.clear_step(who, to, from));
        assert_eq!(COUNTS.get(), if veto { (0, 1) } else { (1, 0) });
    }
    Ok(())
}

/// A captured running fence state cannot turn into a permanent collision exception.
///
/// # Errors
///
/// Propagates admission or fixture errors.
///
/// # Panics
///
/// Fails if crossing succeeds without permission, after expiry or after changing state.
#[test]
fn fence_climb_expiry_and_interruption() -> anyhow::Result<()> {
    let mut body = stock!("87-m10063").to_vec();
    let from = [10766.5_f32, 10258.5, 0.];
    let to = [10766.5, 10259.5, 0.];
    body[3..7].copy_from_slice(&from[0].to_be_bytes());
    body[7..11].copy_from_slice(&from[1].to_be_bytes());
    for (offset, n) in [(72, 10258_i32), (226, 10766), (308, 10766), (321, 10259)] {
        body[offset..offset + 4].copy_from_slice(&n.to_be_bytes());
    }
    let mut hub = Hub::default();
    hub.windows.mapped = true;
    let (who, _viewer) = member(&mut hub, "Runner", 0, from[0])?;
    hub.members.get_mut(&who).unwrap().position = from;
    assert!(!hub.clear_step(who, from, to));
    hub.dispatch(who, &body)?;
    hub.elapsed = Duration::from_secs(2);
    hub.dispatch(who, &body)?;
    hub.elapsed = Duration::from_secs(3);
    assert!(!hub.clear_step(who, from, to));
    hub.dispatch(who, &body)?;
    let walking = Transition::decode(stock!("87-n6183"))?.encode(OnlineId(0), from)?;
    hub.dispatch(who, &walking)?;
    assert!(!hub.clear_step(who, from, to));
    hub.dispatch(who, &body)?;
    assert!(hub.clear_step(who, from, to));
    assert!(!hub.clear_step(who, to, from));
    Ok(())
}

/// Every bundled start has support and at least one unobstructed cardinal exit.
///
/// # Panics
///
/// Fails if the embedded spawn catalog puts a new player in an impassable square.
#[test]
fn collision_default_regions() {
    let mut hub = Hub::default();
    hub.windows.mapped = true;
    let regions = world::regions();
    for (name, _) in &regions {
        let start = world::spawn(&regions, name, "base:unemployed", 0).unwrap();
        let [x, y, z] = start;
        assert!(
            hub.clear_step(SessionId(0), start, start),
            "{name} {start:?}"
        );
        assert!(
            [[1., 0.], [-1., 0.], [0., 1.], [0., -1.]]
                .into_iter()
                .any(|[dx, dy]| hub.clear_step(SessionId(0), start, [x + dx, y + dy, z])),
            "{name} {start:?}"
        );
    }
}
