//! Captured state transitions, roster queries, audio and calendar messages.

mod coverage;

use protocol::{
    connected::OnlineId,
    objects::{DoorReport, GarageReport, Object, Square},
    services::{Clock, Player, Query, Sound, players, roster, user_role},
    state::Transition,
};

/// Loads a complete redacted envelope by its packet and capture frame.
macro_rules! sample {
    ($id:literal) => {
        include_bytes!(concat!("fixtures/services/", $id, ".bin")).as_slice()
    };
}

/// Verifies an ordinary locked-door toggle report including the class-specific suffix.
///
/// # Panics
///
/// Fails if the health, lock state, player or door part boundaries change.
#[test]
fn locked_door_report() {
    use protocol::reference::{Direction::Client, Value::*, decode, encode};
    let body = sample!("197-v721");
    let report = DoorReport::decode(body).unwrap();
    assert!(report.locked && report.key_locked && report.tried_locked);
    assert!(!report.open && !report.tried_barricaded);
    assert_eq!(report.player, Some(OnlineId(0)));
    let fields = decode(body, Client).unwrap();
    assert!(
        fields
            == [
                I32(100),
                I32(100),
                I32(0),
                I8(2),
                Bool(true),
                U8(0),
                U8(17),
                Bool(false),
                Bool(true),
                Bool(true),
                Bool(true),
                Bool(false),
                I32(500),
                I16(0),
                Bool(false),
            ]
    );
    assert_eq!(encode(197, Client, &fields).unwrap(), body);
    boundaries(body, |b| decode(b, Client).is_err());
    coverage::record(body);
    for (offset, byte) in [(16, 0), (17, 1), (18, 255), (22, 2), (28, 128), (30, 1)] {
        let mut bad = body.to_vec();
        bad[offset] = byte;
        assert!(decode(&bad, Client).is_err(), "offset {offset}");
    }
}

/// Checks both reliable messages from the same passage independently.
///
/// # Panics
///
/// Fails if a field, address, player or packet boundary changes.
#[test]
fn solo_door_passage() {
    for (body, open) in [
        (sample!("197-solo-375-closed"), false),
        (sample!("197-solo-375-open"), true),
    ] {
        assert_eq!(
            DoorReport::decode(body).unwrap(),
            DoorReport {
                object: Object {
                    square: Square {
                        x: 10768,
                        y: 10267,
                        z: 0,
                    },
                    index: 3,
                },
                open,
                locked: false,
                key_locked: false,
                tried_locked: false,
                tried_barricaded: false,
                health: 500,
                player: Some(OnlineId(4)),
            }
        );
        let object = Object {
            square: Square {
                x: 10768,
                y: 10267,
                z: 0,
            },
            index: 3,
        };
        assert_eq!(
            DoorReport::unlocked(object, open, OnlineId(4)).unwrap(),
            body
        );
        assert_eq!(
            DoorReport::map_state(object, open, Some(OnlineId(4))).unwrap(),
            body
        );
        boundaries(body, |candidate| DoorReport::decode(candidate).is_err());
        coverage::record(body);
    }
}

/// Restricts observer updates to known ordinary indices and actual player identities.
///
/// # Panics
///
/// Fails if an invalid actor or out-of-scope door can be published.
#[test]
fn door_publication_bounds() {
    let mut object = Object {
        square: Square { x: 8, y: 12, z: 0 },
        index: 2,
    };
    for player in [-1, 1024] {
        assert!(DoorReport::unlocked(object, false, OnlineId(player)).is_err());
    }
    assert!(DoorReport::unlocked(object, false, OnlineId(1023)).is_ok());
    for index in [-1, 1, 4, 258] {
        assert!(DoorReport::unlocked(Object { index, ..object }, true, OnlineId(0)).is_err());
    }
    object.square.z = 1;
    assert!(DoorReport::unlocked(object, true, OnlineId(0)).is_err());
    object.square = Square { x: -1, y: 0, z: 0 };
    assert!(DoorReport::unlocked(object, true, OnlineId(0)).is_err());
}

/// Rejects invalid fields and variants before a report can be interpreted.
///
/// # Panics
///
/// Fails on acceptance of an invalid field or a misread sentinel.
#[test]
fn door_report_bounds() {
    let body = sample!("197-solo-375-open");
    for (offset, value) in [
        (0, 0),
        (2, 198),
        (3, 255),
        (8, 1),
        (12, 1),
        (14, 32),
        (15, 128),
        (16, 0),
        (17, 1),
        (18, 18),
        (19, 2),
        (20, 2),
        (21, 2),
        (22, 2),
        (23, 2),
        (24, 128),
        (28, 4),
        (28, 255),
        (30, 1),
    ] {
        let mut bad = body.to_vec();
        bad[offset] = value;
        assert!(DoorReport::decode(&bad).is_err(), "offset {offset}");
    }
    let mut anonymous = body.to_vec();
    anonymous[28..30].fill(255);
    assert_eq!(DoorReport::decode(&anonymous).unwrap().player, None);
}

/// A four-part garage report includes the clicked part before the neighbors.
///
/// # Panics
///
/// Fails on a wrong part order or acceptance of a duplicate, gap or malformed record.
#[test]
fn garage_reports() {
    use protocol::reference::{Direction::Client, Value::*, decode, encode};
    for (body, open, ys) in [
        (
            sample!("197-garage-open"),
            true,
            [10262, 10263, 10261, 10260],
        ),
        (
            sample!("197-garage-closed"),
            false,
            [10263, 10262, 10261, 10260],
        ),
    ] {
        let mut fields = vec![
            I32(10769),
            I32(ys[0]),
            I32(0),
            I8(1),
            Bool(true),
            U8(0),
            U8(17),
            Bool(open),
            Bool(false),
            Bool(false),
            Bool(false),
            Bool(false),
            I32(500),
            I16(4),
            Bool(true),
            U8(4),
        ];
        for y in ys {
            fields.extend([U8(1), I16(1), I32(10769), I32(y), I8(0)]);
        }
        assert!(decode(body, Client).unwrap() == fields);
        assert_eq!(encode(197, Client, &fields).unwrap(), body);
        boundaries(body, |candidate| decode(candidate, Client).is_err());
        assert!(DoorReport::decode(body).is_err());
        let garage = GarageReport::decode(body).unwrap();
        assert_eq!(garage.door.open, open);
        assert_eq!(garage.door.player, Some(OnlineId(4)));
        assert_eq!(
            garage.parts.iter().map(|o| o.square.y).collect::<Vec<_>>(),
            ys
        );
        assert_eq!(
            GarageReport::state(&garage.parts, open, Some(OnlineId(4))).unwrap(),
            body
        );
        boundaries(body, |candidate| GarageReport::decode(candidate).is_err());
        coverage::record(body);
        for (offset, value) in [
            (31, 255),
            (32, 0),
            (34, 2),
            (38, 0),
            (42, 0),
            (43, 1),
            (54, 0),
        ] {
            let mut bad = body.to_vec();
            bad[offset] = value;
            assert!(decode(&bad, Client).is_err(), "offset {offset}");
        }
        let mut duplicate = body.to_vec();
        duplicate.copy_within(32..44, 44);
        assert!(decode(&duplicate, Client).is_err());
        assert!(GarageReport::decode(&duplicate).is_err());
        for (offset, value) in [(31, 255), (31, 1), (32, 2), (34, 2), (45, 128), (55, 1)] {
            let mut bad = body.to_vec();
            bad[offset] = value;
            assert!(GarageReport::decode(&bad).is_err(), "offset {offset}");
        }
    }
}

/// Checks the other axis, differing part indices and signed floor zero crossings.
///
/// # Panics
///
/// Fails on an invalid identity, gap or out-of-order walk accepted as a garage.
#[test]
fn north_garage_order() {
    let member = |x, index| Object {
        square: Square { x, y: 30, z: -1 },
        index,
    };
    let parts = [member(8, 0), member(7, 2), member(9, 3)];
    let body = GarageReport::state(&parts, false, None).unwrap();
    let report = GarageReport::decode(&body).unwrap();
    assert_eq!(report.parts, parts);
    assert_eq!(report.door.player, None);
    assert!(GarageReport::state(&[], true, None).is_err());
    assert!(GarageReport::state(&parts[..1], true, None).is_err());
    assert!(GarageReport::state(&[parts[0], parts[2], parts[1]], true, None).is_err());
    assert!(GarageReport::state(&[parts[0], member(10, 0)], true, None).is_err());
    assert!(GarageReport::state(&parts, true, Some(OnlineId(-1))).is_err());
}

/// Separates stove activation from timer and temperature settings.
///
/// # Panics
///
/// Fails on changed field widths, invalid activation or nonfinite temperature.
#[test]
fn oven_reports() {
    use protocol::reference::{Direction::Client, Value::*, decode, encode};
    for (body, timer) in [
        (sample!("197-oven-zero"), 0),
        (sample!("197-oven-timer"), 3000),
    ] {
        let fields = [
            I32(10770),
            I32(10268),
            I32(0),
            I8(1),
            Bool(true),
            U8(0),
            U8(16),
            I32(timer),
            F32(50.0),
        ];
        assert!(decode(body, Client).unwrap() == fields);
        assert_eq!(encode(197, Client, &fields).unwrap(), body);
        boundaries(body, |candidate| decode(candidate, Client).is_err());
        assert!(DoorReport::decode(body).is_err());
        coverage::record(body);
        let mut bad = body.to_vec();
        bad[17] = 2;
        assert!(decode(&bad, Client).is_err());
        bad[17] = 0;
        bad[23..].copy_from_slice(&f32::NAN.to_be_bytes());
        assert!(decode(&bad, Client).is_err());
    }
}

/// Verifies all three observed hotbar sizes without applying skill or equipment data.
///
/// # Panics
///
/// Fails on an invalid player reference, table shape, timer or boundary.
#[test]
fn hotbar_reports() {
    use protocol::reference::{Direction::Client, Value::*, decode, encode};
    for (body, slots) in [
        (sample!("199-v151"), 1),
        (sample!("199-v317"), 2),
        (sample!("199-v54"), 3),
    ] {
        let fields = decode(body, Client).unwrap();
        let mut expected = vec![
            U8(2),
            I16(0),
            Bool(true),
            I32(5),
            U8(0),
            Utf("hotbar"),
            U8(2),
            I32(slots),
        ];
        for (index, name) in (1..=slots).zip(["Back", "SmallBeltLeft", "SmallBeltRight"]) {
            expected.extend([U8(1), F64(f64::from(index)), U8(0), Utf(name)]);
        }
        for (key, value) in [
            ("strengthUpTimer", -49970.),
            ("strengthMod", 0.),
            ("fitnessUpTimer", -49970.),
            ("fitnessMod", 0.),
        ] {
            expected.extend([U8(0), Utf(key), U8(1), F64(value)]);
        }
        assert!(fields == expected);
        assert_eq!(encode(199, Client, &fields).unwrap(), body);
        boundaries(body, |b| decode(b, Client).is_err());
        coverage::record(body);
    }
}

/// Checks the one allowed container property and rejects additional mod data.
///
/// # Panics
///
/// Fails on an incorrect parent, bad key, executable payload or malformed label.
#[test]
fn carton_name_report() {
    use protocol::objects::{CartonName, Object, Square};
    let body = sample!("146-v2320");
    let label = CartonName {
        object: Object {
            square: Square {
                x: 100,
                y: 100,
                z: 0,
            },
            index: 2,
        },
        name: "Box01",
    };
    assert_eq!(CartonName::decode(body).unwrap(), label);
    assert_eq!(label.encode().unwrap(), body);
    boundaries(body, |b| CartonName::decode(b).is_err());
    coverage::record(body);
    for (offset, byte) in [
        (3, 1),
        (13, 255),
        (16, 1),
        (20, 2),
        (21, 1),
        (25, 65),
        (56, 2),
        (59, b'<'),
    ] {
        let mut bad = body.to_vec();
        bad[offset] = byte;
        assert!(CartonName::decode(&bad).is_err(), "offset {offset}");
    }
    for name in ["", " x", "<script>", "line\nbreak", &"A".repeat(65)] {
        assert!(CartonName { name, ..label }.encode().is_err());
    }
}

/// Checks the two distinct shout envelopes sent with an ordinary shout gesture.
///
/// # Panics
///
/// Fails if the special noise profile or vocal cue accepts a forged extension.
#[test]
fn shout_reports() {
    use protocol::environment::Shout;
    let noise = sample!("180-v2107");
    let shout = Shout {
        player: OnlineId(0),
        position: [100, 100, 0],
    };
    assert_eq!(Shout::decode(noise).unwrap(), shout);
    assert_eq!(shout.encode().unwrap(), noise);
    boundaries(noise, |b| Shout::decode(b).is_err());
    coverage::record(noise);
    for offset in [18, 22, 23, 27, 30, 32, 33, 34, 35, 38] {
        let mut bad = noise.to_vec();
        bad[offset] ^= 1;
        assert!(Shout::decode(&bad).is_err());
    }
    let cue = sample!("177-v2107");
    assert_eq!(Shout::speaker(cue).unwrap(), OnlineId(0));
    assert_eq!(Shout::voice(OnlineId(0)).unwrap(), cue);
    boundaries(cue, |b| Shout::speaker(b).is_err());
    coverage::record(cue);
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

/// Verifies the reliable one-shot shove sound from the solo action run.
///
/// # Panics
///
/// Fails on an incorrect attachment, cue, flag, length or player substitution.
#[test]
fn solo_shove_sound() {
    let body = sample!("177-solo-shove");
    let sound = Sound::decode(body).unwrap();
    assert_eq!(
        sound,
        Sound {
            player: OnlineId(4),
            cue: "AttackShove",
            stop: None,
            material: false,
        }
    );
    assert_eq!(sound.encode(OnlineId(4)).unwrap(), body);
    let mut rebuilt = body.to_vec();
    rebuilt[4..6].copy_from_slice(&12_i16.to_be_bytes());
    assert_eq!(sound.encode(OnlineId(12)).unwrap(), rebuilt);
    boundaries(body, |bytes| Sound::decode(bytes).is_err());
    for (offset, value) in [(3, 0), (4, 255), (7, 12), (19, 8)] {
        let mut bad = body.to_vec();
        bad[offset] = value;
        assert!(Sound::decode(&bad).is_err());
    }
    coverage::record(body);
}

/// Checks the observed wave names and stages, sound cues and proximity route.
///
/// # Panics
///
/// Fails on unrecognized frames, incorrect fields, truncation or trailing bytes.
#[test]
fn carton_reports() {
    use protocol::social::Request;
    for (body, stage, substate) in [
        (sample!("87-v2040"), 0, false),
        (sample!("87-v2041"), 0, true),
        (sample!("87-v2050"), 2, true),
    ] {
        let event = Transition::decode(body).unwrap();
        assert_eq!(
            (event.name, event.stage, event.substate),
            ("PlayerEmoteState", stage, substate)
        );
        assert!(event.visual());
        assert_eq!(event.encode(OnlineId(0), [100., 100., 0.]).unwrap(), body);
        boundaries(body, |b| Transition::decode(b).is_err());
        coverage::record(body);
    }
    for (body, cue) in [
        (sample!("177-v78"), "CloseBag"),
        (sample!("177-v96"), "EquipBackpackSmall"),
        (sample!("177-v144"), "PutItemInBag"),
        (sample!("177-v156"), "OpenBag"),
        (sample!("177-v224"), "ChestMetalOpen"),
        (sample!("177-v354"), "ChestMetalClose"),
        (sample!("177-v2262"), "CardboardLargeOpen"),
        (sample!("177-v2296"), "CardboardClose"),
    ] {
        let sound = Sound::decode(body).unwrap();
        assert_eq!(
            sound,
            Sound {
                player: OnlineId(0),
                cue,
                stop: None,
                material: false
            }
        );
        assert_eq!(sound.encode(OnlineId(0)).unwrap(), body);
        boundaries(body, |b| Sound::decode(b).is_err());
        coverage::record(body);
    }
    let body = sample!("297-v1460");
    let Request::Radio(routing) = Request::decode(body, |_| None).unwrap() else {
        panic!("expected radio")
    };
    assert!(routing == protocol::social::Routing::proximity([100, 103]).unwrap());
    boundaries(body, |b| Request::decode(b, |_| None).is_err());
    coverage::record(body);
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

/// Exercises the actor sentinel and bounds of indexed state delivery.
///
/// # Panics
///
/// Fails on any lost signed floor or ordinal, or acceptance of invalid addresses.
#[test]
fn indexed_door_state_limits() {
    let mut object = Object {
        square: Square { x: 8, y: 12, z: 0 },
        index: 1,
    };
    for (z, index) in [(-32, 1), (31, 127)] {
        object.square.z = z;
        object.index = index;
        let bytes = DoorReport::map_state(object, false, None).unwrap();
        assert_eq!(&bytes[28..30], &(-1_i16).to_be_bytes());
        let report = DoorReport::decode(&bytes).unwrap();
        assert_eq!(report.object, object);
        assert!(report.player.is_none());
    }
    for id in [-1, 1024] {
        assert!(DoorReport::map_state(object, true, Some(OnlineId(id))).is_err());
    }
    for (z, index) in [(-33, 3), (32, 3), (1, 0), (1, 128)] {
        object.square.z = z;
        object.index = index;
        assert!(DoorReport::map_state(object, true, None).is_err());
    }
}
