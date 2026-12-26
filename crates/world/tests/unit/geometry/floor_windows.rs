//! Dynamic reach masks across the disjoint signed-floor and ground addresses.

use super::*;
use crate::geometry::{FACADES, SIDES, WINDOWS};

/// Checks every frame and leaf against the independent whole-map terrain.
///
/// # Panics
///
/// Fails if a placed object would skip the dynamic query on its original axis.
#[test]
fn barrier_terrain_index() {
    let index = crate::storage::catalog().unwrap();
    let mut missing = Vec::new();
    let mut checked = [0; 2];
    let mut check = |[a, b, c, d, z]: [u8; 5], north: bool, door: bool| {
        let host = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let marked = crate::geometry::terrain::tile(host).is_some_and(|tile| match (door, north) {
            (true, true) => tile.door_north,
            (true, false) => tile.door_west,
            (false, true) => tile.window_north,
            (false, false) => tile.window_west,
        });
        if !marked {
            missing.push((host, north, door));
        }
        checked[usize::from(door)] += 1;
    };
    for &[a, b, c, d, flags] in WINDOWS.iter().chain(SIDES).chain(FACADES) {
        check([a, b, c, d, 0], flags & 2 != 0, false);
    }
    for &[a, b, c, d, z, _, flags, _] in &index.windows {
        check([a, b, c, d, z], flags & 2 != 0, false);
    }
    for &[a, b, c, d, z, _, flags] in &index.doors {
        check([a, b, c, d, z], flags & 2 != 0, true);
    }
    for &[a, b, c, d, z, _, flags] in &index.panels {
        check([a, b, c, d, z], flags & 1 != 0, true);
    }
    assert_eq!(checked, [104_845, 90_855]);
    assert!(
        missing.is_empty(),
        "{} missing edges, first cases {:?}",
        missing.len(),
        &missing[..missing.len().min(10)]
    );
}

/// Checks static damage, orientation and independent clearing of each ordinal.
///
/// # Panics
///
/// Fails on a missing, duplicated or misdirected pane, or if one open pane
/// unexpectedly clears another on the same host.
#[test]
fn barrier_windows() {
    let mut hosts = std::collections::HashMap::<_, Vec<_>>::new();
    for (rows, kind) in [(WINDOWS, 0), (SIDES, 1), (FACADES, 2)] {
        for &[a, b, c, d, flags] in rows {
            let square = [
                i32::from(u16::from_be_bytes([a, b])),
                i32::from(u16::from_be_bytes([c, d])),
                0,
            ];
            let index = match kind {
                0 => 2,
                1 => {
                    if flags & 16 == 0 {
                        2
                    } else {
                        3
                    }
                }
                _ => {
                    if flags & 4 == 0 {
                        1
                    } else {
                        3
                    }
                }
            };
            assert!(crate::geometry::pane(square, index).is_some());
            assert!(hosts.insert(square, vec![(index, flags & 3)]).is_none());
        }
    }
    for &[a, b, c, d, z, i, _, _] in &crate::storage::catalog().unwrap().windows {
        let square = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let index = i16::from(i);
        let placement = window_placement(square, index).unwrap();
        let mask = if matches!(
            placement.condition,
            WindowCondition::Shattered | WindowCondition::Removed
        ) {
            0
        } else if placement.landing.opposite[0] != square[0] {
            1
        } else {
            2
        };
        hosts.entry(square).or_default().push((index, mask));
    }
    for (square, panes) in hosts {
        let mut closed = 0;
        for &(index, mask) in &panes {
            closed |= mask;
            let remaining = panes
                .iter()
                .filter(|(i, _)| *i != index)
                .fold(0, |acc, (_, m)| acc | m);
            assert_eq!(
                closed_windows(square, |n| n == index),
                remaining,
                "{square:?}"
            );
        }
        assert_eq!(closed_windows(square, |_| false), closed);
    }
    assert_eq!(closed_windows([96, 8948, 256], |_| false), 0);
}
