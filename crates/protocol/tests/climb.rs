//! Object and direction constraints for the two sampled climb entries.

mod coverage;

use protocol::state::{Climb, Transition};

/// M9890, a successful initial window crossing proposal.
const WINDOW: &[u8] = include_bytes!("fixtures/services/87-m9890.bin");
/// M10063, a running fence entry with independently sanitized outer position.
const FENCE: &[u8] = include_bytes!("fixtures/services/87-m10063.bin");

/// Returns the first byte after the tag belonging to `key` in `body`.
///
/// # Panics
///
/// Requires the named field in the chosen fixture.
fn field(body: &[u8], key: &[u8]) -> usize {
    body.windows(key.len()).position(|v| v == key).unwrap() + key.len() + 1
}

/// Confirms a structurally valid but unsupported `body` has no crossing.
///
/// # Panics
///
/// Fails if structural acceptance changes, bytes are rewritten or visuals leak.
fn unsupported(body: &[u8]) {
    let transition = Transition::decode(body).unwrap();
    assert_eq!(transition.climb(), None);
    assert!(!transition.visual());
    assert_eq!(
        transition
            .encode(transition.player, transition.position)
            .unwrap(),
        body
    );
}

/// Verifies both sanitized enters and their independent, ordered endpoints.
///
/// # Panics
///
/// Fails on a wrong endpoint, level, ordinal or relay classification.
#[test]
fn observed_crossings() {
    for (body, expected) in [
        (
            WINDOW,
            Climb {
                start: [100, 100, 0],
                end: [101, 100, 0],
                window: Some(2),
            },
        ),
        (
            FENCE,
            Climb {
                start: [102, 106, 0],
                end: [102, 107, 0],
                window: None,
            },
        ),
    ] {
        let transition = Transition::decode(body).unwrap();
        assert_eq!(transition.climb(), Some(expected));
        assert!(!transition.visual());
        coverage::record(body);
    }
}

/// Checks that only one empty-valued matching event on an outer enter qualifies.
///
/// # Panics
///
/// Fails if an alternate stage, composite event, injury or prior state leaks in.
#[test]
fn only_simple_entries() {
    for body in [WINDOW, FENCE] {
        let end = body.len();
        let class_len = usize::from(u16::from_be_bytes([body[18], body[19]]));
        let event = field(body, b"EventClimb") - 1;
        for (offset, byte) in [
            (end - 1, 1),
            (end - 1, 2),
            (20 + class_len, 1),
            (event, b'X'),
            (field(body, b"outcome") + 2, b'f'),
            (field(body, b"prev_state") + 2, b'x'),
            (field(body, b"zombie_on_floor"), 1),
        ] {
            let mut changed = body.to_vec();
            changed[offset] = byte;
            unsupported(&changed);
        }
        let mut compound = body.to_vec();
        compound[event - 10 - 3] = 2;
        compound.splice(end - 4..end - 4, *b"\x00\x01X\x00\x00");
        unsupported(&compound);
        let mut valued = body.to_vec();
        valued[end - 5] = 1;
        valued.insert(end - 4, b'X');
        unsupported(&valued);
    }
}

/// Rejects foreign actors, absent or misplaced panes and unsupported effects.
///
/// # Panics
///
/// Fails if a modified positioning block still grants a simple climb.
#[test]
fn window_identity_and_geometry() {
    let base = field(WINDOW, b"params");
    for (offset, byte) in [
        (0, 0x80),
        (11, 102),
        (15, 101),
        (16, 1),
        (20, 100),
        (24, 99),
        (25, 2),
        (27, 1),
        (28, 2),
        (30, 255),
        (31, 128),
        (35, 100),
        (39, 101),
        (40, 1),
        (41, 1),
        (41, 8),
        (41, 11),
        (41, 13),
        (41, 25),
        (41, 137),
    ] {
        let mut changed = WINDOW.to_vec();
        changed[base + offset] = byte;
        unsupported(&changed);
    }
    let mut missing = WINDOW.to_vec();
    missing.splice(base + 29..base + 41, [0]);
    unsupported(&missing);
    let mut injured = WINDOW.to_vec();
    injured[field(WINDOW, b"scratched")] = 1;
    unsupported(&injured);
}

/// Exercises the other cardinal directions, reverse edge ownership and a basement.
///
/// # Panics
///
/// Fails on a wrong sign, an invalid host or an unexpected loss of the ordinal.
#[test]
fn axes_and_signed_floors() {
    let base = field(WINDOW, b"params");
    for (direction, x, y) in [(0, 100, 99), (2, 99, 100), (4, 100, 101), (6, 101, 100)] {
        let mut changed = WINDOW.to_vec();
        changed[base + 11] = x;
        changed[base + 15] = y;
        changed[base + 16] = 255;
        changed[base + 20] = x;
        changed[base + 24] = y;
        changed[base + 25] = direction;
        changed[base + 35] = x.max(100);
        changed[base + 39] = y.max(100);
        changed[base + 40] = 255;
        let event = Transition::decode(&changed).unwrap();
        assert_eq!(
            event.climb(),
            Some(Climb {
                start: [100, 100, -1],
                end: [i32::from(x), i32::from(y), -1],
                window: Some(2)
            })
        );
    }
}

/// Exercises all fence flags, extreme coordinates and a mismatched direction.
///
/// # Panics
///
/// Fails if a different outcome or an unverified obstacle grants an entry.
#[test]
fn fence_limits() {
    for key in [
        "sheet_rope",
        "counter",
        "scratch",
        "collidable",
        "solid_floor",
        "run",
        "sprint",
    ] {
        let mut changed = FENCE.to_vec();
        changed[field(FENCE, key.as_bytes())] ^= 1;
        unsupported(&changed);
    }
    for (key, value) in [
        ("start_y", i32::MIN),
        ("end_x", i32::MAX),
        ("end_y", 108),
        ("dir", 5),
        ("dir", 0),
    ] {
        let mut changed = FENCE.to_vec();
        let start = field(FENCE, key.as_bytes());
        changed[start..start + 4].copy_from_slice(&value.to_be_bytes());
        unsupported(&changed);
    }
}
