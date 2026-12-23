//! Source-derived furniture placements. These synthetic bytes are **UNVERIFIED**
//! on the wire and do not contribute to packet coverage.

use protocol::{
    login::Error,
    objects::{Object, Response, SpriteId, Square, furniture::Placement},
};

/// Empty cardboard box, previously looted, on a basement square.
const BOX: &[u8] = b"\x86\x00\x81\x01\x00\x00\x01\x74\x12\x60\x00\x02\x01\x00\x0ccardboardbox\
    \x01\x00\x00\x01\x00\x00\x00\x19\x00\x00\x00\x09\x00\x00\x00\x04\xff\xff\xff\xff\
    \x00\x00\x00\x03\x00\x00";

/// Empty filing cabinet with its original looted flag clear.
const CABINET: &[u8] = b"\x86\x00\x81\x01\x00\x00\x00\x98\x10\x60\x00\x02\x01\x00\x0dfilingcabinet\
    \x01\x00\x00\x00\x00\x00\x00\x0f\x00\x00\x00\x09\x00\x00\x00\x04\xff\xff\xff\xff\
    \x00\x00\x00\x03\x00\x00";

/// First placement of a full-health, empty carton on an ordinary floor.
const MOVED: &[u8; 150] =
    b"\x86\x00\x81\x01\x12\x00\x01\x74\x12\x60\x00\x02\x01\x00\x0ccardboardbox\
    \x01\x00\x00\x00\x00\x00\x00\x19\x00\x00\x00\x40\x01\xc0\x00\xa8\
    \x00\x00\x00\x14\x00\x01\x74\x12\x00\x00\x00\x01\
    \x00\x00\x00\x01\x00\x00\x0ditemCondition\x02\x00\x00\x00\x02\
    \x00\x00\x05value\x01\x40\x24\x00\x00\x00\x00\x00\x00\
    \x00\x00\x03max\x01\x40\x24\x00\x00\x00\x00\x00\x00\
    \x00\x12ZombieThumpGeneric\x00\x00\x00\x09\x00\x00\x00\x04\xff\xff\xff\xff\
    \x00\x00\x00\x01\x01\x00";

/// Checks the special-object address, intact condition and alternate table order.
///
/// # Errors
///
/// Propagates unexpected rejection of a complete class-18 placement.
#[test]
fn first_carton_placement_includes_thumpable_state() -> Result<(), Error> {
    let entry = Placement {
        object: Object {
            square: Square { x: 9, y: 4, z: -1 },
            index: 1,
        },
        sprite: SpriteId(95250),
        looted: false,
    };
    assert_eq!(entry.encode_moved_carton()?, MOVED);
    assert!(Placement::decode_moved_carton(MOVED)? == entry);
    let mut reversed = *MOVED;
    reversed[80..112].rotate_left(17);
    assert!(Placement::decode_moved_carton(&reversed)? == entry);
    assert!(Placement::decode(MOVED).is_err());
    assert!(Placement::decode(CABINET)?.encode_moved_carton().is_err());
    assert!(Placement::decode(BOX)?.encode_moved_carton().is_err());
    Ok(())
}

/// Checks the source-derived crate capacities, health and repeated sprite identity.
///
/// # Errors
///
/// Propagates failure to encode or decode a valid placement.
///
/// # Panics
///
/// Fails on incorrect attributes or acceptance of a changed health value.
#[test]
fn pristine_crate_placement() -> Result<(), Error> {
    for (id, kind, capacity, health) in [
        (54307_i32, "smallcrate", 25_i32, 30_i32),
        (5136, "crate", 60, 112),
        (5139, "crate", 40, 112),
        (193536, "militarycrate", 50, 75),
        (193537, "militarycrate", 50, 75),
        (193544, "militarycrate", 50, 75),
        (193545, "militarycrate", 50, 75),
    ] {
        let mut entry = Placement::decode_moved_carton(MOVED)?;
        entry.sprite = SpriteId(id);
        let mut body = entry.encode_moved_carton()?;
        let extension = 23 + kind.len();
        assert_eq!(&body[15..15 + kind.len()], kind.as_bytes());
        assert_eq!(&body[extension - 4..extension], &capacity.to_be_bytes());
        assert_eq!(&body[extension + 8..extension + 12], &health.to_be_bytes());
        assert_eq!(&body[extension + 12..extension + 16], &id.to_be_bytes());
        assert!(Placement::decode_moved_carton(&body)? == entry);
        body[extension + 11] ^= 1;
        assert!(Placement::decode_moved_carton(&body).is_err());
    }
    Ok(())
}

/// Checks a W978-style chest on bare floor, with base condition and no thumpable data.
///
/// # Errors
///
/// Propagates rejection of a supported face or complete condition table.
///
/// # Panics
///
/// Fails on an unexpected class, capacity, flags, length or accepted damaged data.
#[test]
fn placed_chest_has_only_base_condition() -> Result<(), Error> {
    let mut entry = Placement::decode_moved_carton(MOVED)?;
    for (id, face) in [(95260, "S"), (95261, "E"), (95262, "N"), (95263, "W")] {
        entry.sprite = SpriteId(id);
        assert_eq!(
            protocol::objects::furniture::chest_face(entry.sprite),
            Some(face)
        );
        let mut body = entry.encode_moved_carton()?;
        assert_eq!(body.len(), 104);
        assert_eq!(body[4], 0);
        assert_eq!(
            &body[9..29],
            b"\x60\0\x06\x01\0\x06locker\x01\0\0\0\0\0\0\x0a"
        );
        assert_eq!(&body[29..86], &MOVED[55..112]);
        assert_eq!(&body[86..], &MOVED[132..]);
        assert!(Placement::decode_moved_carton(&body)? == entry);
        assert!(Placement::decode(&body).is_err());
        body[85] ^= 1;
        assert!(Placement::decode_moved_carton(&body).is_err());
    }
    Ok(())
}

/// Rejects truncation, excess data, altered extensions and ambiguous list membership.
#[test]
fn moved_carton_is_a_strict_subset() {
    for end in 0..MOVED.len() {
        assert!(Placement::decode_moved_carton(&MOVED[..end]).is_err());
    }
    let mut extra = MOVED.to_vec();
    extra.push(0);
    assert!(Placement::decode_moved_carton(&extra).is_err());
    for offset in (0..132).chain([148, 149]) {
        let mut invalid = *MOVED;
        invalid[offset] ^= 1;
        assert!(
            Placement::decode_moved_carton(&invalid).is_err(),
            "offset {offset}"
        );
    }
}

/// Checks exact class-0 framing and the shorter removal address for unchanged order.
///
/// # Errors
///
/// Propagates unexpected rejection of a supported placement or removal.
#[test]
fn ordinary_furniture_uses_a_square_object_index() -> Result<(), Error> {
    let object = Object {
        square: Square { x: 9, y: 4, z: -1 },
        index: 3,
    };
    for (body, sprite, looted) in [(BOX, 95250, true), (CABINET, 38928, false)] {
        let placement = Placement {
            object,
            sprite: SpriteId(sprite),
            looted,
        };
        assert_eq!(placement.encode()?, body);
        assert!(Placement::decode(body)? == placement);
    }
    assert_eq!(
        Response::RemoveItem(object).encode()?,
        [0x86, 0, 132, 0, 0, 0, 9, 0, 0, 0, 4, 255, 0, 3]
    );
    Ok(())
}

/// Rejects each truncation, appended data and inconsistent container metadata.
#[test]
fn rejects_unknown_or_partial_records() {
    for body in [BOX, CABINET] {
        for end in 0..body.len() {
            assert!(Placement::decode(&body[..end]).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(Placement::decode(&extra).is_err());
    }
    for (offset, value) in [
        (2, 130),
        (3, 0),
        (4, 18),
        (8, 20),
        (9, 0x64),
        (11, 6),
        (12, 2),
        (13, 255),
        (14, 11),
        (15, b'X'),
        (27, 0),
        (29, 1),
        (30, 2),
        (34, 24),
        (35, 255),
        (40, 1),
        (46, 223),
        (47, 255),
        (49, 128),
        (51, 1),
        (52, 1),
    ] {
        let mut invalid = BOX.to_vec();
        invalid[offset] = value;
        assert!(Placement::decode(&invalid).is_err(), "offset {offset}");
    }
}

/// Checks supported sprite variants and local square and index limits.
///
/// # Errors
///
/// Propagates codec failures for valid addresses or supported sprite variants.
#[test]
fn bounds_are_checked_before_writing() -> Result<(), Error> {
    let mut entry = Placement::decode(BOX)?;
    entry.object.index = i16::MAX;
    entry.object.square = Square {
        x: 65535,
        y: 0,
        z: -32,
    };
    for sprite in [38928, 38929, 95248, 95249, 95250, 95251] {
        entry.sprite = SpriteId(sprite);
        assert!(Placement::decode(&entry.encode()?)? == entry);
    }
    for sprite in [-1, 38927, 38930, 95247, 95252] {
        assert!(
            Placement {
                sprite: SpriteId(sprite),
                ..entry
            }
            .encode()
            .is_err()
        );
    }
    entry.object.index = -1;
    assert!(entry.encode().is_err());
    entry.object.index = 0;
    entry.object.square.z = 32;
    assert!(entry.encode().is_err());
    entry.object.square.z = 31;
    entry.object.square.x = 65536;
    assert!(entry.encode().is_err());
    Ok(())
}
