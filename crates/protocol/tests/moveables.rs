//! Source-derived furniture requests using the sanitized N39079 and N39861 layouts.
//!
//! The fixtures preserve structure but omit the original strings. Substituting
//! names from the reference code cannot establish live compatibility.

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Error, Furniture, FurnitureMode, ItemId},
};

/// Redacted object request with a six-byte mode and a 48-entry cursor.
const OBJECT: &[u8] = include_bytes!("fixtures/equipment/object.bin");

/// Redacted inventory request with a five-byte mode and a 48-entry cursor.
const INVENTORY: &[u8] = include_bytes!("fixtures/equipment/inventory.bin");

/// Synthetic sprite identifier matching both samples' original byte count.
const SPRITE: &str = "fixture_1234567890123456789012";

/// Substitutes the reference argument names and a synthetic face for `mode`.
///
/// # Panics
///
/// Fails if a fixture or the supplied mode no longer matches the expected layout.
fn request(mode: &str) -> Vec<u8> {
    let place = mode == "place";
    let mut body = if place { INVENTORY } else { OBJECT }.to_vec();
    for (offset, text) in [
        (9, "ISMoveablesAction"),
        (35, "character"),
        (51, "square"),
        (70, "mode"),
        (77, mode),
        (if place { 85 } else { 86 }, "origSpriteName"),
        (if place { 102 } else { 103 }, SPRITE),
        (if place { 135 } else { 136 }, "object"),
        (if place { 145 } else { 158 }, "direction"),
        (if place { 157 } else { 170 }, "W"),
        (if place { 161 } else { 174 }, "item"),
        (if place { 176 } else { 182 }, "moveCursor"),
    ] {
        assert_eq!(usize::from(body[offset - 1]), text.len());
        body[offset..offset + text.len()].copy_from_slice(text.as_bytes());
    }
    body
}

/// Distinguishes the three cursor operations without interpreting the ordinary table.
///
/// # Errors
///
/// Propagates an unexpected decode failure.
///
/// # Panics
///
/// Fails on mismatched targets or acceptance of the original redacted names.
#[test]
fn cursor_operations() -> Result<(), Error> {
    let player = OnlineId(4);
    for redacted in [OBJECT, INVENTORY] {
        assert!(Furniture::decode(redacted, player).is_err());
    }
    for (operation, mode) in [
        ("pickup", FurnitureMode::Pickup(1)),
        ("rotate", FurnitureMode::Rotate(1)),
        ("place", FurnitureMode::Place(ItemId(700))),
    ] {
        let body = request(operation);
        let action = Furniture::decode(&body, player)?;
        assert_eq!(action.action, ActionId(7));
        assert_eq!(action.square, [1200, 3400, 0]);
        assert_eq!(action.mode, mode);
        assert_eq!(action.sprite, SPRITE);
        assert_eq!(action.direction, Some("W"));
        assert!(Furniture::decode(&body, OnlineId(5)).is_err());
    }
    let mut no_face = request("pickup");
    no_face.splice(167..171, [27]);
    assert_eq!(Furniture::decode(&no_face, player)?.direction, None);
    no_face[77..83].copy_from_slice(b"rotate");
    assert!(Furniture::decode(&no_face, player).is_err());
    Ok(())
}

/// Checks envelope, ordered keys, same-tile object, root item and cursor limits.
///
/// # Panics
///
/// Fails if a mismatched reference, invalid key, unsupported value, incomplete,
/// oversized or trailing input can become a furniture request.
#[test]
fn reject_inconsistent_cursor() {
    let invalid = |body: &[u8]| Furniture::decode(body, OnlineId(4)).is_err();
    let body = request("pickup");
    for end in 0..body.len() {
        assert!(invalid(&body[..end]), "end {end}");
    }
    assert!(invalid(&[body.as_slice(), &[0]].concat()));
    assert!(invalid(&[body.as_slice(), &[0; 16 * 1024]].concat()));
    for (offset, value) in [
        (2, 121),
        (3, 0),
        (4, 2),
        (6, 1),
        (31, 7),
        (35, b'x'),
        (47, 255),
        (77, b'x'),
        (103, b'/'),
        (143, 2),
        (144, 255),
        (149, 1),
        (154, 1),
        (170, b'X'),
        (178, 6),
        (182, b'x'),
        (196, 65),
    ] {
        let mut bad = body.clone();
        bad[offset] = value;
        assert!(invalid(&bad), "offset {offset}");
    }
    let mut place = request("place");
    place[168] = 1;
    assert!(invalid(&place));
    place[168] = 0;
    place[169..173].fill(255);
    assert!(invalid(&place));
}
