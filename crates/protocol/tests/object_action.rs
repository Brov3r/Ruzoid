//! Captured object and ground requests and one independent sound cue.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Error, ObjectAction, ObjectActionKind, Packet, PlowAction, Source},
    services::Sound,
};

/// Expected client fields from the two solo runs, in sanitized reference order.
const SAMPLES: &[Sample] = &[
    Sample {
        body: include_bytes!("fixtures/equipment/curtain-toggle.bin"),
        actor: 46,
        object: 57,
        expected: ObjectAction {
            action: ActionId(9),
            kind: ObjectActionKind::Curtain,
            square: [1200, 3400, 0],
            index: 4,
        },
    },
    Sample {
        body: include_bytes!("fixtures/equipment/radio-power.bin"),
        actor: 62,
        object: 75,
        expected: ObjectAction {
            action: ActionId(10),
            kind: ObjectActionKind::RadioPower,
            square: [1200, 3401, 0],
            index: 4,
        },
    },
    Sample {
        body: include_bytes!("fixtures/equipment/window-toggle.bin"),
        actor: 45,
        object: 58,
        expected: ObjectAction {
            action: ActionId(15),
            kind: ObjectActionKind::Window,
            square: [1200, 3400, 0],
            index: 3,
        },
    },
    Sample {
        body: include_bytes!("fixtures/equipment/curtain-remove.bin"),
        actor: 47,
        object: 58,
        expected: ObjectAction {
            action: ActionId(16),
            kind: ObjectActionKind::RemoveSheet,
            square: [1200, 3400, 0],
            index: 4,
        },
    },
    Sample {
        body: include_bytes!("fixtures/equipment/take-water.bin"),
        actor: 45,
        object: 71,
        expected: ObjectAction {
            action: ActionId(21),
            kind: ObjectActionKind::Drink,
            square: [1201, 3400, 0],
            index: 5,
        },
    },
    Sample {
        body: include_bytes!("fixtures/equipment/stove-toggle.bin"),
        actor: 47,
        object: 60,
        expected: ObjectAction {
            action: ActionId(22),
            kind: ObjectActionKind::Stove,
            square: [1202, 3400, 0],
            index: 1,
        },
    },
    Sample {
        body: include_bytes!("fixtures/equipment/light-toggle.bin"),
        actor: 47,
        object: 60,
        expected: ObjectAction {
            action: ActionId(23),
            kind: ObjectActionKind::Light,
            square: [1203, 3400, 0],
            index: 3,
        },
    },
    Sample {
        body: include_bytes!("fixtures/equipment/bulb-remove.bin"),
        actor: 67,
        object: 85,
        expected: ObjectAction {
            action: ActionId(24),
            kind: ObjectActionKind::RemoveBulb,
            square: [1203, 3400, 0],
            index: 3,
        },
    },
];

/// One full request and offsets independently established from the original capture.
struct Sample {
    /// Full sanitized ID 122 game envelope.
    body: &'static [u8],
    /// First byte of the embedded OnlineID.
    actor: usize,
    /// NetObject type byte after the object value tag.
    object: usize,
    /// Decoded fields including the remapped address.
    expected: ObjectAction,
}

/// Validates the complete `body` and projects an authenticated request.
///
/// # Errors
///
/// Propagates malformed framing or rejected table fields.
fn parse(body: &[u8]) -> Result<Option<ObjectAction>, Error> {
    Packet::decode(body, Source::Client)?.object_action(OnlineId(4))
}

/// Compares each request's exact fields, actor and envelope with the capture.
///
/// # Panics
///
/// Fails on an incorrect operation, reference, square, index or identity check.
#[test]
fn object_action_captures() {
    for sample in SAMPLES {
        let packet = Packet::decode(sample.body, Source::Client).unwrap();
        assert_eq!(
            packet.object_action(OnlineId(4)).unwrap(),
            Some(sample.expected)
        );
        assert_eq!(packet.encode().unwrap(), sample.body);
        assert_eq!(packet.plow_action(OnlineId(4)).unwrap(), None);
        for id in [-1, 0, 5, 1024] {
            assert!(packet.object_action(OnlineId(id)).is_err());
        }
        assert!(Packet::decode(sample.body, Source::Server).is_err());
        coverage::record(sample.body);
    }
    let other = include_bytes!("fixtures/equipment/wait-standing.bin");
    assert_eq!(parse(other).unwrap(), None);
}

/// Rejects truncated or oversized bodies and unexpected fields under known names.
///
/// # Panics
///
/// Fails if unsafe references, alternate actor slots or incompatible tags parse.
#[test]
fn object_action_boundaries() {
    for Sample {
        body,
        actor,
        object,
        ..
    } in SAMPLES
    {
        for end in 0..body.len() {
            assert!(parse(&body[..end]).is_err());
        }
        for len in [body.len() + 1, 16_385] {
            let mut bad = body.to_vec();
            bad.resize(len, 0);
            assert!(parse(&bad).is_err());
        }
        for (offset, value) in [
            (3, 0),
            (4, 2),
            (6, 1),
            (actor - 2, b'x'),
            (actor - 1, 7),
            (actor + 1, 8),
            (actor + 2, 255),
            (object - 2, b'x'),
            (object - 1, 8),
            (*object, 0),
            (object + 1, 255),
            (object + 3, 1),
            (object + 7, 255),
            (object + 11, 32),
        ] {
            let mut bad = body.to_vec();
            bad[offset] = value;
            assert!(parse(&bad).is_err(), "offset {offset}");
        }
    }
    let radio = include_bytes!("fixtures/equipment/radio-power.bin");
    for (offset, value) in [(27, 3), (31, b'x'), (38, b'x'), (90, b'x'), (103, 1)] {
        let mut bad = *radio;
        bad[offset] = value;
        assert!(parse(&bad).is_err());
    }
}

/// Limits water and light requests to the observed mode, null item and flag.
///
/// # Panics
///
/// Fails on an accepted alternative mode, unconfirmed flag or different item field.
#[test]
fn object_action_water_and_bulb() {
    let water = include_bytes!("fixtures/equipment/take-water.bin");
    for (offset, value) in [(55, 1), (86, b'x'), (101, 1), (101, 2)] {
        let mut bad = *water;
        bad[offset] = value;
        assert!(parse(&bad).is_err());
    }
    let bulb = include_bytes!("fixtures/equipment/bulb-remove.bin");
    for (offset, value) in [(39, b'x'), (73, b'x'), (100, b'x'), (104, 7)] {
        let mut bad = *bulb;
        bad[offset] = value;
        assert!(parse(&bad).is_err());
    }
}

/// Checks a complete bare-handed plowing request including its unindexed square.
///
/// # Panics
///
/// Fails if a foreign actor, invalid target, tool, short or oversized packet is accepted.
#[test]
fn object_action_plowing() {
    let body = include_bytes!("fixtures/equipment/plow-ground.bin");
    let packet = Packet::decode(body, Source::Client).unwrap();
    assert_eq!(
        packet.plow_action(OnlineId(4)).unwrap(),
        Some(PlowAction {
            action: ActionId(20),
            square: [1200, 3400, 0]
        })
    );
    assert_eq!(packet.object_action(OnlineId(4)).unwrap(), None);
    assert_eq!(packet.encode().unwrap(), body);
    assert!(packet.plow_action(OnlineId(8)).is_err());
    for end in 0..body.len() {
        assert!(Packet::decode(&body[..end], Source::Client).is_err());
    }
    for len in [75, 16_385] {
        let mut large = body.to_vec();
        large.resize(len, 0);
        assert!(Packet::decode(&large, Source::Client).is_err());
    }
    for (offset, value) in [
        (26, 2),
        (41, 5),
        (42, 255),
        (46, b'x'),
        (56, 7),
        (57, 255),
        (65, 32),
        (69, b'x'),
        (73, 1),
    ] {
        let mut bad = *body;
        bad[offset] = value;
        assert!(
            Packet::decode(&bad, Source::Client)
                .and_then(|v| v.plow_action(OnlineId(4)))
                .is_err()
        );
    }
    coverage::record(body);
}

/// Verifies the independently emitted cue without implying successful removal.
///
/// # Panics
///
/// Fails on a wrong player, name, material flag or envelope length.
#[test]
fn object_action_curtain_sound() {
    let body = include_bytes!("fixtures/services/177-solo-curtain.bin");
    let sound = Sound::decode(body).unwrap();
    assert_eq!(
        sound,
        Sound {
            player: OnlineId(4),
            cue: "CurtainSheetRemove",
            stop: None,
            material: false,
        }
    );
    assert_eq!(sound.encode(OnlineId(4)).unwrap(), body);
    for end in 0..body.len() {
        assert!(Sound::decode(&body[..end]).is_err());
    }
    assert!(Sound::decode(&[body.as_slice(), &[0]].concat()).is_err());
    coverage::record(body);
}
