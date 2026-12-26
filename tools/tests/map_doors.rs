//! Synthetic object ordering, sprite pairing and clearance checks.

use super::*;

/// Creates a floor, door wall and ordinary west leaf in loader order.
fn station() -> [Tile; 3] {
    [
        Tile {
            floor: true,
            diamond: true,
            ..Tile::default()
        },
        Tile {
            walls: 1,
            door_wall: 1,
            ..Tile::default()
        },
        Tile {
            door: 1,
            skip: true,
            ..Tile::default()
        },
    ]
}

/// Checks signed floor identity and room membership across two source cells.
///
/// # Errors
///
/// Propagates an unexpected synthetic stack rejection.
///
/// # Panics
///
/// Fails on a wrong ordinal, floor alias, side flag or accepted malformed input.
#[test]
fn seam_and_higher_wall_priority() -> Result<()> {
    let [floor, wall, door] = station();
    let mut cell = Cell {
        origin: [5, 4],
        min: -2,
        count: 64,
        rooms: HashMap::new(),
        tiles: vec![
            floor,
            wall,
            Tile {
                overlay: true,
                attachment: 1,
                ..Tile::default()
            },
            Tile {
                overlay: true,
                switch: true,
                ..Tile::default()
            },
            door,
            Tile {
                ordered_wall: true,
                ..Tile::default()
            },
        ],
    };
    let stream = (0u32..6).flat_map(u32::to_le_bytes).collect::<Vec<_>>();
    let rooms = HashSet::from([[4, 255, 4, 0, 254], [5, 0, 4, 0, 0]]);
    let mut scratch = Vec::new();
    assert_eq!(
        site(&cell, [0, 0, 254], &stream, &rooms, &mut scratch)?,
        Some([5, 0, 4, 0, 254, 4, 25])
    );
    cell.tiles[4].door = 2;
    assert_eq!(
        site(&cell, [0, 0, 0], &stream, &rooms, &mut scratch)?,
        Some([5, 0, 4, 0, 0, 4, 22])
    );
    assert!(site(&cell, [0, 0, 0], &[1], &rooms, &mut scratch).is_err());
    assert!(site(&cell, [0, 0, 0], &99u32.to_le_bytes(), &rooms, &mut scratch).is_err());
    Ok(())
}

/// Separates initial state from static control eligibility.
///
/// # Errors
///
/// Propagates an unexpected pairing failure.
///
/// # Panics
///
/// Fails if a forced lock can be bypassed via its open sprite, or the
/// constructor accepts a missing or ambiguous partner.
#[test]
fn paired_open_leaf_retains_special_lock() -> Result<()> {
    let [floor, wall, mut door] = station();
    door.special_door = true;
    let mut tiles = HashMap::from([("sheet_3".to_owned(), door)]);
    assert!(pairs(&mut tiles).is_err());
    tiles.insert("sheet_5".to_owned(), door);
    assert!(pairs(&mut tiles).is_err());
    tiles.insert("sheet_5".to_owned(), Tile::default());
    pairs(&mut tiles)?;
    assert_eq!(leaf(&[floor, wall, tiles["sheet_3"]]), Some((2, 1)));
    assert_eq!(leaf(&[floor, wall, tiles["sheet_5"]]), Some((2, 33)));
    Ok(())
}

/// Verifies that uncertain stacks grant no controls and attachments use no slot.
///
/// # Panics
///
/// Fails on a wrong index, guessed mixed stack or missed obstruction.
#[test]
fn exclude_ambiguous_stacks_and_obstructions() {
    let [floor, wall, door] = station();
    assert_eq!(leaf(&station()), Some((2, 17)));
    assert_eq!(
        leaf(&[
            floor,
            wall,
            door,
            Tile {
                blocks_glass: true,
                ..Tile::default()
            }
        ]),
        Some((2, 1))
    );
    assert_eq!(
        leaf(&[
            floor,
            Tile {
                decoration: true,
                ..Tile::default()
            },
            wall,
            door
        ]),
        Some((2, 17))
    );
    for replacement in [
        Tile {
            skip: true,
            ..Tile::default()
        },
        Tile {
            frame: 2,
            ..Tile::default()
        },
        Tile {
            multipart: true,
            ..door
        },
        door,
        floor,
    ] {
        assert!(leaf(&[floor, wall, replacement, door]).is_none());
    }
}

/// Checks independent doors in decorative frames and true multipart rejection.
///
/// # Panics
///
/// Fails if a frame-only flag suppresses a single leaf or a true double
/// door receives an ordinary address.
#[test]
fn decorative_wall_and_corner_trim_have_distinct_ordinals() {
    let [floor, wall, door] = station();
    let painted = Tile {
        multipart: true,
        ..wall
    };
    let trim = Tile {
        overlay: true,
        attached_se: true,
        skip: true,
        ..Tile::default()
    };
    let corner = Tile {
        southeast: true,
        skip: true,
        ..Tile::default()
    };
    assert_eq!(leaf(&[floor, painted, door]), Some((2, 17)));
    assert_eq!(
        leaf(&[
            floor,
            painted,
            Tile {
                multipart: true,
                ..door
            }
        ]),
        None
    );
    assert_eq!(leaf(&[floor, corner, trim, painted, door]), Some((3, 17)));
    assert_eq!(leaf(&[floor, trim, painted, door, corner]), Some((4, 17)));
}

/// Distinguishes a replaced floor from a freestanding rug and perpendicular glass.
///
/// # Panics
///
/// Fails on an extra base ordinal, a missing rug or an overlapping opening.
#[test]
fn floor_and_window_replacements() {
    let [floor, wall, door] = station();
    let rug = Tile {
        rug: true,
        custom_item: true,
        movable: true,
        skip: true,
        ..Tile::default()
    };
    let frame = Tile {
        frame: 2,
        skip: true,
        ..Tile::default()
    };
    let pane = Tile {
        pane: 2,
        skip: true,
        ..Tile::default()
    };
    let combined = Tile { frame: 2, ..pane };
    assert_eq!(leaf(&[floor, floor, wall, door]), Some((2, 17)));
    let attached = Tile {
        attached_floor: true,
        ..floor
    };
    assert_eq!(leaf(&[attached, wall, attached, door]), Some((2, 17)));
    assert_eq!(leaf(&[attached, wall, floor, door]), None);
    assert_eq!(leaf(&[floor, rug, wall, door]), Some((3, 17)));
    assert_eq!(leaf(&[floor, frame, wall, door, pane]), Some((3, 17)));
    assert_eq!(leaf(&[floor, wall, door, combined]), Some((3, 17)));
    assert_eq!(
        leaf(&[
            floor,
            wall,
            door,
            Tile {
                frame: 1,
                pane: 1,
                ..combined
            }
        ]),
        None
    );
}

/// Checks the addresses of fixed glass, bare frames and trailing furniture.
///
/// # Panics
///
/// Fails when an overlapping opening or solid crate can grant a control.
#[test]
fn addressable_does_not_imply_controllable() {
    let [floor, wall, door] = station();
    let fixed = Tile {
        pane: 2,
        full_window: true,
        permanent: true,
        skip: true,
        ..Tile::default()
    };
    let opening = Tile {
        frame: 1,
        wall_type: true,
        skip: true,
        ..Tile::default()
    };
    let frame = Tile {
        door_frame: 1,
        ..Tile::default()
    };
    let base = Tile {
        carton: 6,
        compartment: true,
        capacity: 60,
        solid_trans: true,
        blocks_glass: true,
        ..Tile::default()
    };
    let upper = Tile {
        upper: 1,
        replacement: -1,
        ..base
    };
    assert_eq!(leaf(&[floor, wall, fixed, door]), Some((3, 17)));
    assert_eq!(leaf(&[floor, opening, frame, door]), Some((3, 1)));
    assert_eq!(leaf(&[floor, wall, door, base, upper]), Some((2, 1)));
    assert!(leaf(&[floor, base, upper, wall, door]).is_none());
}
