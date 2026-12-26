//! Swept movement, floor topology and interaction boundaries.

use super::*;

/// Returns an unbounded synthetic plain with the specified `changes` applied.
fn plain(changes: &[([i32; 3], Tile)]) -> impl Fn([i32; 3]) -> Option<Surface> + '_ {
    move |square| {
        let tile = changes.iter().find(|(p, _)| *p == square).map_or(
            Tile {
                floor: true,
                ..Tile::default()
            },
            |(_, tile)| *tile,
        );
        Some(Surface {
            tile,
            ..Surface::default()
        })
    }
}

/// Traversal inspects intermediate tiles, endpoints on edges and reversed segments.
#[test]
fn crossings_between_reports() {
    let a = [6.5, 1.5, 0.];
    let b = [10.5, 1.5, 0.];
    for tile in [
        Tile {
            west: true,
            ..Tile::default()
        },
        Tile {
            solid: true,
            ..Tile::default()
        },
        Tile {
            solid_trans: true,
            ..Tile::default()
        },
        Tile {
            water: true,
            ..Tile::default()
        },
        Tile {
            hoppable_west: true,
            ..Tile::default()
        },
        Tile {
            window_west: true,
            ..Tile::default()
        },
    ] {
        let map = [(
            [8, 1, 0],
            Tile {
                floor: true,
                ..tile
            },
        )];
        assert!(!walk(a, b, plain(&map)));
        assert!(!walk(b, a, plain(&map)));
        assert!(!walk(a, [8., 1.5, 0.], plain(&map)));
        assert!(walk([6., 0.5, 0.], [10., 0.5, 0.], plain(&map)));
    }
    assert!(walk(a, b, plain(&[])));
    assert!(!walk(a, b, plain(&[([8, 1, 0], Tile::default())])));
    assert!(!walk(a, b, |p| if p[0] == 8 {
        None
    } else {
        plain(&[])(p)
    }));
}

/// The player footprint clips ends of walls but can slide parallel to them.
#[test]
fn bevels_and_overlap_escape() {
    let map = [(
        [8, 2, 0],
        Tile {
            floor: true,
            west: true,
            ..Tile::default()
        },
    )];
    let allowed = |a, b| walk(a, b, plain(&map));
    assert!(!allowed([7.5, 1.8, 0.], [8.5, 1.8, 0.]));
    assert!(allowed([7.5, 1.69, 0.], [8.5, 1.69, 0.]));
    assert!(allowed([7.7, 1., 0.], [7.7, 4., 0.]));
    assert!(!allowed([7.5, 2.5, 0.], [7.8, 2.5, 0.]));
    assert!(allowed([7.85, 2.5, 0.], [7.5, 2.5, 0.]));
    assert!(!allowed([7.85, 2.5, 0.], [8.5, 2.5, 0.]));
    assert!(!allowed([7.5, 1.5, 0.], [8.5, 2.5, 0.]));
    assert!(allowed([7.76, 1.8, 0.], [7.82, 1.76, 0.]));
}

/// Touching the inside of a corner is blocked from either direction on all four edges.
#[test]
fn both_diagonal_routes() {
    let a = [7.5, 7.5, 0.];
    let b = [8.5, 8.5, 0.];
    for (p, west) in [
        ([8, 7, 0], true),
        ([7, 8, 0], false),
        ([8, 8, 0], true),
        ([8, 8, 0], false),
    ] {
        let map = [(
            p,
            Tile {
                floor: true,
                west,
                north: !west,
                cut_west: west,
                cut_north: !west,
                ..Tile::default()
            },
        )];
        for (start, end) in [(a, b), (b, a)] {
            assert!(!walk(start, end, plain(&map)));
            assert!(!reach(start, end, plain(&map)));
        }
        assert!(!reach([7.9, 7.6, 0.], b, plain(&map)));
    }
    assert!(walk(a, b, plain(&[])));
}

/// Blocked access and blocked walking use different predicates on the same edges.
#[test]
fn solid_storage_and_windows() {
    let a = [3.5, 3.5, 0.];
    let b = [3.5, 4.5, 0.];
    let map = [(
        [3, 4, 0],
        Tile {
            floor: true,
            solid: true,
            ..Tile::default()
        },
    )];
    assert!(reach(a, b, plain(&map)));
    assert!(!walk(a, b, plain(&map)));
    for open in [true, false] {
        let load = |p| {
            let mut s = plain(&[])(p)?;
            if p == [3, 4, 0] {
                s.barriers = Barriers {
                    walk: NORTH,
                    reach: if open { 0 } else { NORTH },
                };
            }
            Some(s)
        };
        assert_eq!(reach(a, b, load), open);
        assert!(!walk(a, b, load));
    }
    let near = [
        (
            [3, 4, 0],
            Tile {
                floor: true,
                solid_trans: true,
                ..Tile::default()
            },
        ),
        (
            [4, 4, 0],
            Tile {
                floor: true,
                window_west: true,
                ..Tile::default()
            },
        ),
    ];
    assert!(walk(a, b, plain(&near)));
    assert!(!reach(a, b, |_| None));
}

/// Only a connected top step permits crossing between signed levels in either direction.
#[test]
fn stairs_and_signed_levels() {
    for north in [true, false] {
        let pos = |n| if north { [3, n, -1] } else { [n, 3, -1] };
        let mut map = [0, 1, 2]
            .map(|step| {
                (
                    pos(5 - i32::from(step)),
                    Tile {
                        floor: true,
                        stairs: Some(Stairs { north, step }),
                        ..Tile::default()
                    },
                )
            })
            .to_vec();
        // An upper floor must have an opening over the last step.
        map.push(([3, 3, 0], Tile::default()));
        let high = if north {
            [3.5, 2.5, 0.]
        } else {
            [2.5, 3.5, 0.]
        };
        let low = if north {
            [3.5, 6.5, -1.]
        } else {
            [6.5, 3.5, -1.]
        };
        assert!(walk(low, high, plain(&map)));
        assert!(walk(high, low, plain(&map)));
        assert!(!walk(high, low, plain(&map[..3])));
        assert!(!walk(low, high, plain(&map[..3])));
        assert!(!walk(low, high, plain(&[])));
        assert!(!walk(high, low, plain(&[])));
        assert!(!walk(low, [high[0], high[1], -1.], plain(&map)));
        assert!(!walk(
            [3.5, 3.5, -1.],
            if north {
                [4.5, 3.5, -1.]
            } else {
                [3.5, 4.5, -1.]
            },
            plain(&map)
        ));
        assert!(!reach(
            [3.5, 3.5, -1.],
            [high[0], high[1], -1.],
            plain(&map)
        ));
        assert!(!reach(low, high, plain(&map)));
    }
}

/// Invalid coordinates cannot cause an unbounded scan or any lookup.
#[test]
fn invalid_segments() {
    let a = [1.5, 1.5, 0.];
    for b in [
        [f32::NAN, 0., 0.],
        [1., f32::INFINITY, 0.],
        [1., 2., 32.],
        [1., 1., 0.5],
        [1., 1., 2.],
        [65000., 1., 0.],
        [-0.1, 1., 0.],
    ] {
        assert!(!walk(a, b, |_| panic!("unexpected lookup")));
        assert!(!reach(b, a, |_| panic!("unexpected lookup")));
    }
    assert!(!walk(a, [1.5, 1.5, 1.], plain(&[])));
}

/// The two stair orientations connect real landings in the embedded world.
///
/// # Panics
///
/// Fails if a side railing or top wall makes the corresponding landing unreachable.
#[test]
fn stairs_in_muldraugh() {
    for (base, landing) in [
        ([10607.5, 9906.5, 0.], [10607.5, 9903.5, 1.]),
        ([10614.5, 10222.5, 0.], [10611.5, 10222.5, 1.]),
    ] {
        let map = |p| {
            super::super::terrain::tile(p).map(|tile| Surface {
                tile,
                ..Surface::default()
            })
        };
        assert!(walk(base, landing, map), "{base:?}");
        assert!(walk(landing, base, map), "{landing:?}");
    }
}
