//! Integration of the compact terrain directory with static object indices.

use super::*;

/// Checks a closed garage's moving edge and independent cuts on the same axis.
///
/// # Panics
///
/// Fails on a permanently blocked garage or removal of another object's cut.
#[test]
fn garage_cut_belongs_to_moving_panel() {
    let garage = tile([88, 8914, 0]).unwrap();
    assert!(garage.door_north && !garage.north && !garage.cut_north);
    let separate = tile([5479, 9650, 0]).unwrap();
    assert!(separate.door_west && separate.cut_west && !separate.west);
    let wall = tile([1374, 5910, 0]).unwrap();
    assert!(wall.door_west && wall.cut_west && wall.west);
}

/// Cross-checks both legacy reach directions on every indexed door axis.
///
/// # Panics
///
/// Fails if a traditional opaque-wall mask prevents the dynamic owner
/// from deciding access across one of the 90,855 placed door members.
#[test]
fn reach_masks_leave_door_axes_to_dynamic_state() {
    let map = crate::storage::catalog().unwrap();
    let mut total = 0;
    for (rows, panel) in [(&map.doors, false), (&map.panels, true)] {
        for &[a, b, c, d, z, _, flags] in rows {
            let x = u16::from_be_bytes([a, b]);
            let y = u16::from_be_bytes([c, d]);
            let z = i8::from_be_bytes([z]);
            let north = if panel {
                flags & 1 != 0
            } else {
                flags & 3 == 2
            };
            let (u, v) = if north { (x, y - 1) } else { (x - 1, y) };
            for (p, q, r, s) in [(x, y, u, v), (u, v, x, y)] {
                let center = [f32::from(p) + 0.5, f32::from(q) + 0.5, f32::from(z)];
                assert!(crate::geometry::reachable(
                    center,
                    [i32::from(r), i32::from(s), i32::from(z)]
                ));
            }
            total += 1;
        }
    }
    assert_eq!(total, 90_855);
}

/// Checks independent client stacks on both sides of a source-cell corner.
///
/// # Panics
///
/// Fails on a relocated water, tree, cut, basement, ground void or room.
#[test]
fn placed_cells_and_holes() {
    let plain = Tile {
        floor: true,
        ..Tile::default()
    };
    for square in [[10752, 10240, 0], [10751, 10239, 0], [438, 9926, -2]] {
        assert_eq!(tile(square), Some(plain));
    }
    assert_eq!(tile([0, 8704, 1]), Some(Tile::default()));
    assert_eq!(tile([11520, 768, 0]), Some(Tile::default()));
    assert_eq!(tile([314, 9785, 0]), None);
    assert_eq!(
        tile([0, 4800, 0]),
        Some(Tile {
            water: true,
            solid_trans: true,
            ..plain
        })
    );
    assert_eq!(
        tile([0, 5176, 0]),
        Some(Tile {
            tree: true,
            solid: true,
            ..plain
        })
    );
    assert_eq!(
        tile([9, 8713, 0]),
        Some(Tile {
            tree: true,
            ..plain
        })
    );
    assert_eq!(
        tile([10770, 10270, 0]),
        Some(Tile {
            southeast: true,
            ..plain
        })
    );
    assert!(tile([114, 8924, 0]).unwrap().vehicle_garage);
}

/// Tests real stair sequences and the collision ownership of nearby openings.
///
/// # Panics
///
/// Fails on reversed stair axes, lost upper landings or a mutable object
/// accidentally turned into a permanently blocking wall or solid.
#[test]
fn stair_runs_and_dynamic_edges() {
    for (x, y, north, dx, dy) in [(10607, 9904, true, 0, 1), (10612, 10222, false, 1, 0)] {
        for offset in 0u8..=2 {
            let d = i32::from(offset);
            let step = tile([x + d * dx, y + d * dy, 0]).unwrap();
            assert!(step.floor);
            assert_eq!(
                step.stairs,
                Some(Stairs {
                    north,
                    step: 2 - offset
                })
            );
        }
        assert!(tile([x - dx, y - dy, 1]).unwrap().floor);
    }
    let pane = tile([10766, 10273, 0]).unwrap();
    assert!(pane.window_west && pane.cut_west && pane.solid_trans && !pane.west);
    let front = tile([10768, 10267, 0]).unwrap();
    assert!(front.door_north && !front.north && !front.cut_north);
    let gate = tile([921, 11438, 0]).unwrap();
    assert!(gate.door_west && !gate.west && !gate.hoppable_west);
    let carton = tile([10608, 9964, 1]).unwrap();
    assert!(carton.movable && !carton.solid && !carton.solid_trans);
}

/// Checks the entire catalogue of movable origins and destinations.
///
/// # Panics
///
/// Fails if a mutable furnishing site is omitted, duplicated by a
/// static blocker or placed over unsupported terrain.
#[test]
fn mutable_sites_remain_dynamic() {
    let sites = &crate::storage::catalog().unwrap().sites;
    assert_eq!(sites.len(), 17_122);
    for &[a, b, c, d, z, _] in sites {
        let tile = tile([
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ])
        .unwrap();
        assert!(tile.floor && tile.movable && !tile.water && !tile.solid && !tile.solid_trans);
    }
}

/// Rejects coordinates outside physical map and elevation bounds.
///
/// # Panics
///
/// Fails on an alias to valid geometry or a missing known floor.
#[test]
fn signed_level_bounds() {
    for pos in [
        [-1, 0, 0],
        [0, -1, 0],
        [78 * 256, 0, 0],
        [0, 63 * 256, 0],
        [10770, 10270, -33],
        [10770, 10270, 32],
        [i32::MAX, i32::MIN, 0],
    ] {
        assert_eq!(tile(pos), None);
    }
    assert!(tile([10770, 10270, 0]).unwrap().floor);
}
