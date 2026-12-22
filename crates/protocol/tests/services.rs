//! Captured state transitions, roster queries, audio and calendar messages.

mod coverage;

use protocol::{
    connected::OnlineId,
    services::{Clock, Player, Query, Sound, players, roster, user_role},
    state::Transition,
};

/// Loads a complete redacted envelope by its packet and capture frame.
macro_rules! sample {
    ($id:literal) => {
        include_bytes!(concat!("fixtures/services/", $id, ".bin")).as_slice()
    };
}

/// Checks the two vocal cue variants and gesture start and end from run S.
///
/// # Panics
///
/// Fails on unknown gesture fields, invalid framing or misattribution.
#[test]
fn live_gestures() {
    use protocol::services::Voice;
    for (body, cue) in [
        (sample!("177-s2803"), Voice::Hey),
        (sample!("177-s2817"), Voice::Psst),
    ] {
        assert_eq!(Voice::decode(body), Ok((OnlineId(4), cue)));
        assert_eq!(cue.encode(OnlineId(4)).unwrap(), body);
        boundaries(body, |bytes| Voice::decode(bytes).is_err());
        coverage::record(body);
    }
    for (body, name, stage) in [
        (sample!("87-s1894"), "PlayerExtState", 0),
        (sample!("87-s2803"), "PlayerEmoteState", 0),
        (sample!("87-s2830"), "PlayerEmoteState", 2),
    ] {
        let event = Transition::decode(body).unwrap();
        assert!(event.visual());
        assert_eq!(
            (event.name, event.stage, event.player),
            (name, stage, OnlineId(4))
        );
        boundaries(body, |bytes| Transition::decode(bytes).is_err());
        coverage::record(body);
    }
}
/// Checks each truncated prefix of `body` and an overlong variant with `invalid`.
///
/// # Panics
///
/// Fails if the supplied decoder accepts a malformed frame.
fn boundaries(body: &[u8], invalid: impl Fn(&[u8]) -> bool) {
    for n in 0..body.len() {
        assert!(invalid(&body[..n]), "prefix {n}");
    }
    assert!(invalid(&[body, &[0]].concat()));
}

/// Verifies header-only messages and the independent response sharing ID 187.
///
/// # Panics
///
/// Fails on wrong identity, account order, names, latency or framing.
#[test]
fn roster_and_mod_hook() {
    for (body, expected) in [
        (sample!("187-n4117"), Query::Players),
        (sample!("208-n4131"), Query::ModData),
    ] {
        assert_eq!(Query::decode(body), Ok(expected));
        boundaries(body, |bytes| Query::decode(bytes).is_err());
        coverage::record(body);
    }
    let entries = [
        Player {
            account: "AAAAAAAA",
            display: "AAAAAAAA",
            ping: 0,
        },
        Player {
            account: "BBBBBB",
            display: "BBBBBB",
            ping: 0,
        },
    ];
    for (body, expected) in [
        (sample!("187-m439"), &entries[..0]),
        (sample!("187-n4139"), &entries[..]),
    ] {
        assert_eq!(players(body).unwrap(), expected);
        assert_eq!(roster(expected).unwrap(), body);
        boundaries(body, |bytes| players(bytes).is_err());
        coverage::record(body);
    }
    assert!(players(&[0x86, 0, 187, 127, 255, 255, 255]).is_err());
}

/// Checks regular-speed time and the ordinary role independently of player admission.
///
/// # Panics
///
/// Fails on differing calendar fields, invalid hour acceptance or role bytes.
#[test]
fn time_and_role() {
    let body = sample!("106-n112");
    let time = Clock {
        hour: 10.379_127_5,
        nights: 0,
    };
    assert_eq!(Clock::decode(body), Ok(time));
    assert_eq!(time.encode().unwrap(), body);
    boundaries(body, |bytes| Clock::decode(bytes).is_err());
    coverage::record(body);
    assert!(
        Clock {
            hour: f32::NAN,
            nights: 0
        }
        .encode()
        .is_err()
    );
    let user = sample!("304-n4123");
    assert_eq!(user_role(OnlineId(4)).unwrap(), user);
    coverage::record(user);
}

/// Checks player attachments against both sides of three observed broadcasts.
///
/// # Panics
///
/// Fails on invalid flag handling, changed cues, identities or framing.
#[test]
fn attached_audio() {
    for (input, output, cue, material, stop) in [
        (
            sample!("177-n7767"),
            sample!("177-n7769"),
            "RummageInInventory",
            false,
            None,
        ),
        (
            sample!("177-n29875"),
            sample!("177-n29877"),
            "BareHandsHit",
            true,
            None,
        ),
        (
            sample!("184-n7798"),
            sample!("184-n7801"),
            "RummageInInventory",
            false,
            Some(false),
        ),
    ] {
        let sound = Sound {
            player: OnlineId(0),
            cue,
            material,
            stop,
        };
        assert_eq!(Sound::decode(input).unwrap(), sound);
        assert_eq!(sound.encode(OnlineId(0)).unwrap(), output);
        boundaries(input, |bytes| Sound::decode(bytes).is_err());
        coverage::record(input);
        coverage::record(output);
    }
}

/// Checks the state vocabulary and both sides of a location update.
///
/// # Panics
///
/// Fails on the wrong state, stage, coordinates, truncated data or an unsafe relay.
#[test]
fn state_transitions() {
    for (body, name) in [
        (sample!("87-n447"), "PlayerAimState"),
        (sample!("87-n477"), "IdleState"),
        (sample!("87-n6183"), "player.PlayerMovementState"),
        (sample!("87-n6184"), "player.PlayerMovementState"),
        (sample!("87-n7767"), "PlayerActionsState"),
        (sample!("87-n7768"), "PlayerActionsState"),
        (sample!("87-n9097"), "SwipeStatePlayer"),
        (sample!("87-n10054"), "PlayerStrafeState"),
        (sample!("87-n15965"), "PlayerSitOnGroundState"),
        (sample!("87-n16198"), "PlayerGetUpState"),
        (sample!("87-n17066"), "FitnessState"),
        (sample!("87-n29159"), "BumpedState"),
        (sample!("87-n34985"), "PlayerSitOnFurnitureState"),
        (sample!("87-m2916"), "PlayerFallDownState"),
        (sample!("87-m9782"), "OpenWindowState"),
        (sample!("87-m9890"), "ClimbThroughWindowState"),
        (sample!("87-m10063"), "ClimbOverFenceState"),
        (sample!("87-l654"), "PlayerExtState"),
    ] {
        let event = Transition::decode(body).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(event.name, name);
        assert_eq!(event.position, [100.0, 100.0, 0.0]);
        assert_eq!(event.stage, 0);
        assert_eq!(event.player, OnlineId(0));
        assert_eq!(event.encode(OnlineId(0), event.position).unwrap(), body);
        boundaries(body, |bytes| Transition::decode(bytes).is_err());
        coverage::record(body);
    }
    let movement = Transition::decode(sample!("87-n6183")).unwrap();
    assert!(movement.visual());
    assert_eq!(
        movement.encode(OnlineId(0), movement.position).unwrap(),
        sample!("87-n6184")
    );
    assert!(!Transition::decode(sample!("87-n7767")).unwrap().visual());
    let mut invalid = sample!("87-n6183").to_vec();
    invalid[3..7].copy_from_slice(&f32::NAN.to_be_bytes());
    assert!(Transition::decode(&invalid).is_err());
    let mut unknown = sample!("87-n477").to_vec();
    unknown[20] = b'X';
    assert!(Transition::decode(&unknown).is_err());
}
