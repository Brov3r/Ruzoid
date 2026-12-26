//! Independent checks of mutable edges against indexed map slots.

use super::*;

/// A demolished wall releases the original axis while preserving support.
///
/// # Panics
///
/// Fails on an alias to another axis, floor or object slot.
#[test]
fn remove_and_rebuild() {
    for (host, north) in [
        ([10771, 10272, 0], false),
        ([10768, 10264, 0], true),
        ([10648, 10404, -1], false),
    ] {
        let removed = Record {
            host,
            north,
            index: 1,
            shape: Shape::Removed,
        };
        assert!(removed.valid());
        assert!(
            !Record {
                index: 0,
                ..removed
            }
            .valid()
        );
        assert!(
            !Record {
                north: !north,
                ..removed
            }
            .valid()
        );
        let mut surface = Surface {
            tile: terrain::tile(host).unwrap(),
            ..Surface::default()
        };
        assert!(if north {
            surface.tile.north
        } else {
            surface.tile.west
        });
        removed.apply(&mut surface);
        assert!(surface.tile.floor);
        assert!(
            !surface.tile.west
                && !surface.tile.cut_west
                && !surface.tile.north
                && !surface.tile.cut_north
        );
        let frame = Record {
            shape: Shape::Wall {
                level: 0,
                health: 90,
            },
            ..removed
        };
        if host == [10771, 10272, 0] {
            assert!(frame.valid());
        }
        frame.apply(&mut surface);
        assert_eq!(
            (surface.tile.hoppable_north, surface.tile.hoppable_west),
            (north, !north)
        );
        let wall = Record {
            shape: Shape::Wall {
                level: 3,
                health: 850,
            },
            ..removed
        };
        wall.apply(&mut surface);
        assert_eq!(
            (surface.tile.cut_north, surface.tile.cut_west),
            (north, !north)
        );
        assert!(!surface.tile.hoppable_north && !surface.tile.hoppable_west);
        assert!(
            !Record {
                shape: Shape::Wall {
                    level: 3,
                    health: 751
                },
                ..wall
            }
            .valid()
        );
    }
}

/// Both sides block the original edge, even if it would otherwise be open.
///
/// # Panics
///
/// Fails on an unsupported stack, a shifted index or an unknown supporting object.
#[test]
fn two_sided_barricades() {
    for (host, index, north) in [([10772, 10270, 0], 3, false), ([10764, 10311, 0], 2, true)] {
        for opposite in [false, true] {
            let board = Record {
                host,
                index,
                north,
                shape: Shape::Boards {
                    opposite,
                    planks: [1000, 1500, 0, 0],
                },
            };
            assert!(board.valid(), "{board:?}");
            assert_eq!(board.ordinal(), Some(if opposite { 1 } else { index + 1 }));
            for planks in [[0; 4], [0, 1000, 0, 0], [1501, 0, 0, 0], [1000, 0, 0, -1]] {
                assert!(
                    !Record {
                        shape: Shape::Boards { opposite, planks },
                        ..board
                    }
                    .valid()
                );
            }
            assert!(!Record { index: 0, ..board }.valid());
            let mut surface = Surface::default();
            board.apply(&mut surface);
            assert_eq!(surface.barriers.walk, if north { NORTH } else { WEST });
            assert_eq!(surface.barriers.walk, surface.barriers.reach);
        }
    }
}
