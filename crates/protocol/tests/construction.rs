//! Source-derived construction requests and observed common ID 122 phases.

mod coverage;

use protocol::{
    connected::OnlineId,
    construction::{Build, Corner, Kind, Material, Phase, Request, Source, phase},
    equipment::{ActionId, ItemId, Packet, Source as Sender},
    objects::{Object, Square},
    reference::{self, Direction},
};

/// Online identity shared by these primary-slot requests.
const ACTOR: OnlineId = OnlineId(4);
/// Synthetic target used for all variants.
const SQUARE: Square = Square {
    x: 100,
    y: 101,
    z: -1,
};
/// Selected object with its independent square ordinal.
const TARGET: Object = Object {
    square: SQUARE,
    index: 3,
};

/// Builds an entity request for a fifteen-byte test name and rotation.
///
/// The UI inventory references include a bag, the floor and a cabinet.
fn entity(name: &[u8; 15], face: f64) -> Vec<u8> {
    let mut body = b"\x86\x00\x7b\x07\x01\x00\x00".to_vec();
    for coordinate in [100.0_f32, 101.0, -1.0] {
        body.extend(coordinate.to_be_bytes());
    }
    body.extend([u8::from(matches!(face, 2.0 | 4.0)), 0, 0]);
    body.extend(
        b"\x00\x00\x00\x03\x01\x00\x04Type\x01\x00\x10ISBuildIsoEntity\x01\x00\x04Name\x01\x00\x0f",
    );
    body.extend(name);
    body.extend(b"\x01\x00\x09Arguments\x04\x00\x00\x00\x04\x01\x00\x09character\x08\x00\x04\x00");
    body.extend(b"\x01\x00\x0aobjectInfo\x12\x00\x0f");
    body.extend(name);
    body.extend(b"\x01\x00\x07nSprite\x02");
    body.extend(face.to_be_bytes());
    body.extend(b"\x01\x00\x0acontainers\x1a\x00\x00\x00\x04");
    body.extend(b"\x09\x07\x00\x00\x09\x08\x00\x00\x00\x00\x00\x0b");
    body.extend(b"\x09\x09\x00\x00\x00\x64\x00\x00\x00\x65\xff\x00");
    body.extend(b"\x09\x04\x00\x00\x00\x64\x00\x00\x00\x65\xff\x00\x03\x00\x00");
    body
}

/// Builds an ordered timed constructor with an optional material or wall suffix.
///
/// # Panics
///
/// Requires a test action name shorter than 256 bytes.
fn timed(name: &[u8], count: u8, extra: &[u8]) -> Vec<u8> {
    let mut body = b"\x86\x00\x7a\x07\x01\x00\x00".to_vec();
    body.extend([0, u8::try_from(name.len()).unwrap()]);
    body.extend(name);
    body.extend([0, 0, 0, 0, 0, count]);
    body.extend(b"\x01\x00\x09character\x08\x00\x04\x00\x01\x00\x04item\x07\x01\x00\x03");
    body.extend(b"\x00\x00\x00\x64\x00\x00\x00\x65\xff");
    body.extend(extra);
    body
}

/// Checks a complete structural proposal, then every truncated prefix and one suffix.
///
/// # Panics
///
/// Fails on acceptance of a bad length or identity, or a changed action.
fn check(body: &[u8], kind: Kind<'_>) {
    let request = Request::decode(body, ACTOR).unwrap();
    assert_eq!(request.action, ActionId(7));
    assert_eq!(request.kind, kind);
    assert!(Request::decode(body, OnlineId(5)).is_err());
    for n in 0..body.len() {
        assert!(Request::decode(&body[..n], ACTOR).is_err());
    }
    let mut extra = body.to_vec();
    extra.push(0);
    assert!(Request::decode(&extra, ACTOR).is_err());
}

/// Checks both entity constructors including a rotation toward the opposite side.
///
/// # Panics
///
/// Fails on a missing bag, inventory, cabinet or floor or a wrong rotation.
#[test]
fn entity_construction() {
    for (name, face) in [
        (b"WoodenWallFrame", 1_u8),
        (b"WoodenWallFrame", 2),
        (b"BarricadePlanks", 3),
        (b"BarricadePlanks", 4),
    ] {
        let body = entity(name, f64::from(face));
        check(
            &body,
            Kind::Build(Build {
                square: SQUARE,
                north: matches!(face, 2 | 4),
                sprite: "",
                entity: std::str::from_utf8(name).unwrap(),
                face,
                containers: vec![
                    Source::Inventory,
                    Source::Bag(ItemId(11)),
                    Source::Floor {
                        square: SQUARE,
                        tiles: vec![],
                    },
                    Source::Station {
                        object: TARGET,
                        index: 0,
                    },
                ],
            }),
        );
        let parsed = reference::decode(&body, Direction::Client).unwrap();
        assert_eq!(
            reference::encode(123, Direction::Client, &parsed).unwrap(),
            body
        );
    }
}

/// Checks all three target classes, materials and corner selections.
///
/// # Panics
///
/// Fails on a wrong reference, item interpretation or ambiguous material.
#[test]
fn demolition_and_boards() {
    for (number, corner) in [
        (-1.0_f64, Corner::Whole),
        (0.0, Corner::West),
        (1.0, Corner::North),
    ] {
        let mut extra = b"\x01\x00\x0dcornerCounter\x02".to_vec();
        extra.extend(number.to_be_bytes());
        let body = timed(b"ISDestroyStuffAction", 3, &extra);
        check(
            &body,
            Kind::Destroy {
                object: TARGET,
                corner,
            },
        );
        assert!(matches!(
            Packet::decode(&body, Sender::Client).unwrap(),
            Packet::TimedRequest { .. }
        ));
    }
    for (sheet, bar, material) in [
        (0, 0, Material::Plank),
        (1, 0, Material::SheetMetal),
        (0, 1, Material::MetalBar),
    ] {
        let mut extra = b"\x01\x00\x07isMetal\x05".to_vec();
        extra.push(sheet);
        extra.extend(b"\x01\x00\x0aisMetalBar\x05");
        extra.push(bar);
        let body = timed(b"ISBarricadeAction", 4, &extra);
        check(
            &body,
            Kind::Barricade {
                object: TARGET,
                material,
            },
        );
    }
    let body = timed(b"ISUnbarricadeAction", 2, &[]);
    check(&body, Kind::Unbarricade { object: TARGET });
}

/// Exercises copied and malformed references, counts, booleans and numeric fields.
///
/// # Panics
///
/// Fails if a forged branch or disallowed credential is accepted.
#[test]
fn forged_construction() {
    let name = b"WoodenWallFrame";
    for face in [0.0, 5.0, 1.5, f64::NAN, f64::INFINITY] {
        assert!(Request::decode(&entity(name, face), ACTOR).is_err());
    }
    let body = entity(name, 1.0);
    let inventory = body.len() - 39;
    for (offset, byte) in [
        (2, 139),
        (3, 0),
        (4, 2),
        (6, 1),
        (19, 2),
        (inventory - 1, 127),
        (inventory, 8),
        (inventory + 3, 1),
        (inventory + 7, 1),
        (inventory + 23, 128),
        (inventory + 35, 255),
    ] {
        let mut bad = body.clone();
        bad[offset] = byte;
        assert!(Request::decode(&bad, ACTOR).is_err(), "offset {offset}");
    }
    for x in [-1.0, 1.25, 65536.0, f32::NAN, f32::INFINITY] {
        let mut bad = body.clone();
        bad[7..11].copy_from_slice(&x.to_be_bytes());
        assert!(Request::decode(&bad, ACTOR).is_err());
    }
    let mut mismatch = body;
    let at = mismatch
        .windows(name.len())
        .position(|v| v == name)
        .unwrap();
    mismatch[at] = b'X';
    assert!(Request::decode(&mismatch, ACTOR).is_err());
    let metals = b"\x01\x00\x07isMetal\x05\x01\x01\x00\x0aisMetalBar\x05\x01";
    assert!(Request::decode(&timed(b"ISBarricadeAction", 4, metals), ACTOR).is_err());
    let mut wrong = b"\x01\x00\x0dcornerCounter\x02".to_vec();
    wrong.extend(f64::NAN.to_be_bytes());
    assert!(Request::decode(&timed(b"ISDestroyStuffAction", 3, &wrong), ACTOR).is_err());
}

/// Verifies private ID 122 responses against sanitized timed-action records.
///
/// # Panics
///
/// Fails on wrong identity, state, duration or different phase layouts.
#[test]
fn construction_phases() {
    for (reference, state, expected) in [
        (
            9,
            Phase::Reject,
            &include_bytes!("fixtures/equipment/rejected.bin")[..],
        ),
        (
            7,
            Phase::Accept(100),
            &include_bytes!("fixtures/equipment/accepted.bin")[..],
        ),
        (
            7,
            Phase::Done,
            &include_bytes!("fixtures/equipment/done.bin")[..],
        ),
    ] {
        let action = ActionId(reference);
        assert_eq!(phase(false, action, ACTOR, state).unwrap(), expected);
        coverage::record(expected);
        let build = phase(true, action, ACTOR, state).unwrap();
        assert_eq!(build[2], 123);
        assert_eq!(build[3..], expected[3..]);
        assert!(reference::decode(&build, Direction::Server).is_ok());
    }
    for id in [122, 123] {
        let body = [0x86, 0, id, 7, 0, 0, 0];
        assert_eq!(
            Request::decode(&body, ACTOR).unwrap().kind,
            Kind::Cancel { build: id == 123 }
        );
    }
    assert!(phase(false, ActionId(0), ACTOR, Phase::Done).is_err());
    assert!(phase(true, ActionId(1), OnlineId(1024), Phase::Reject).is_err());
    assert!(phase(true, ActionId(1), ACTOR, Phase::Accept(-1)).is_err());
}
