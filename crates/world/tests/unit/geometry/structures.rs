//! Real map checks for object counts and ownership before construction.

use super::*;

/// Verifies that an omitted object, a hole, a surface without a second
/// object, two overlapping objects and unresolved metadata stay distinct.
///
/// # Panics
///
/// Fails on an out-of-range placement, hidden count or an unsafe append.
#[test]
fn floor_and_initial_ordinals() {
    for p in [
        [-1, 0, 0],
        [0, -1, 0],
        [10770, 10270, 32],
        [i32::MAX; 3],
        [314, 9785, 0],
    ] {
        assert_eq!(count(p), None);
        assert!(!only_floor(p));
        assert_eq!(wall(p, 1), None);
    }
    assert_eq!(count([0, 8704, 1]), Some(0));
    assert!(!only_floor([0, 8704, 1]));
    for p in [[10770, 10271, 0], [10770, 10270, 1], [438, 9926, -2]] {
        assert_eq!(count(p), Some(1));
        assert!(only_floor(p));
    }
    assert_eq!(count([0, 4800, 0]), Some(1));
    assert!(!only_floor([0, 4800, 0]));
    assert_eq!(count([10765, 10270, 0]), Some(2));
    assert!(!only_floor([10765, 10270, 0]));
    assert_eq!(count([6504, 5438, 0]), Some(10));
}

/// Exercises a painted wall with attached trim, commercial masonry and
/// a basement wall. The ordinal belongs to the single edge only.
///
/// # Panics
///
/// Fails on a missed wall, an accepted corner or destruction of an unrelated property.
#[test]
fn independent_axes_and_attachments() {
    for (p, other, north) in [
        ([10771, 10272, 0], [10770, 10272, 0], false),
        ([10684, 10310, 0], [10684, 10309, 0], true),
        ([10648, 10404, -1], [10647, 10404, -1], false),
        ([10753, 10210, 1], [10753, 10209, 1], true),
    ] {
        let w = wall(p, 1).unwrap();
        assert_eq!(w.north, north);
        assert_eq!(w.opposite(p), other);
        assert!(only_floor(other));
        assert_eq!(count(p), Some(2));
        for n in [-1, 0, 2, i16::MAX] {
            assert_eq!(wall(p, n), None);
        }
        let mut host = terrain::tile(p).unwrap();
        assert_eq!((host.north, host.west), (north, !north));
        assert_eq!((host.cut_north, host.cut_west), (north, !north));
        host.vehicle_garage = true;
        host.hoppable_north = true;
        w.remove(&mut host);
        assert_eq!(
            host,
            Tile {
                floor: true,
                vehicle_garage: true,
                hoppable_north: true,
                ..Tile::default()
            }
        );
    }
    // Corner, independent storage and lamp, frame under a door and frame under a window.
    for p in [
        [10766, 10270, 0],
        [10771, 10273, 0],
        [10772, 10270, 0],
        [10764, 10311, 0],
    ] {
        assert_eq!(wall(p, 1), None);
    }
}

/// Checks examples of a last-slot opening and intervening additional objects.
///
/// # Panics
///
/// Fails on an unsafe append, uncertain opposite floor or unexpected ordinal.
#[test]
fn barricade_insertion_slots() {
    assert_eq!(count([10772, 10270, 0]), Some(4));
    assert!(only_floor([10771, 10270, 0]));
    assert_eq!(count([10764, 10311, 0]), Some(3));
    assert!(only_floor([10764, 10310, 0]));
    // This pane is ordinal two, with one more object on its host and a bed opposite it.
    assert_eq!(count([10758, 10267, 0]), Some(4));
    assert!(!only_floor([10757, 10267, 0]));
}

/// Converts an immutable catalog `row` to a square with signed floor.
///
/// # Panics
///
/// Fails if the fixture does not carry its five-byte location.
fn square(row: &[u8]) -> [i32; 3] {
    [
        i32::from(u16::from_be_bytes([row[0], row[1]])),
        i32::from(u16::from_be_bytes([row[2], row[3]])),
        i32::from(i8::from_be_bytes([row[4]])),
    ]
}

/// Cross-checks every previously indexed door, pane and storage slot
/// against the new shared object counts.
///
/// # Panics
///
/// Fails if a known opening lacks a slot, any known slot is too high
/// or an unresolved terrain placement is accidentally authorized.
#[test]
fn coverage_against_existing_addresses() {
    let catalog = crate::storage::catalog().unwrap();
    let mut openings = 0;
    let mut check = |p, ordinal| {
        assert!(count(p).is_some_and(|n| n > ordinal), "{p:?} #{ordinal}");
        assert_eq!(wall(p, 1), None);
        openings += 1;
    };
    for row in catalog.doors.iter().chain(catalog.panels.iter()) {
        check(square(row), row[5]);
    }
    for row in &catalog.windows {
        check(square(row), row[5]);
    }
    use crate::geometry::{FACADES, SIDES, WINDOWS};
    for (source, rows) in [(0, WINDOWS), (1, SIDES), (2, FACADES)] {
        for &[a, b, c, d, flags] in rows {
            let ordinal = match source {
                0 => 2,
                1 => 2 + (flags >> 4),
                _ => {
                    if flags & 4 == 0 {
                        1
                    } else {
                        3
                    }
                }
            };
            check(square(&[a, b, c, d, 0]), ordinal);
        }
    }
    assert_eq!(openings, 90_855 + 104_845);
    let mut unresolved = Vec::new();
    for row in &catalog.rows {
        let p = square(row);
        match count(p) {
            Some(n) => assert!(n > row[5]),
            None => {
                assert!(terrain::tile(p).is_none());
                unresolved.push(p);
            }
        }
    }
    assert_eq!(unresolved, [[11797, 6855, 0], [11798, 6855, 0]]);
}
