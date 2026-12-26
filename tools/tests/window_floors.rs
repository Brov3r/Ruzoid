//! Signed layer, corner wall and permanent pane loader checks.

use super::*;

/// Resolves a synthetic layer list crossing the west edge of a cell.
///
/// # Panics
///
/// Fails on an invalid test stack or unresolved placement.
fn resolve(tiles: Vec<Tile>) -> Vec<Candidate> {
    let layers: Vec<u8> = (0..u32::try_from(tiles.len()).unwrap())
        .flat_map(u32::to_le_bytes)
        .collect();
    let cell = Cell {
        origin: [5, 4],
        min: -2,
        count: 64,
        rooms: HashMap::new(),
        tiles,
    };
    candidates(&cell, [0, 30, 255], &layers).unwrap()
}

/// Checks a signed cross-cell pair and loader ordinals at a wall corner.
///
/// # Panics
///
/// Fails if a matching overlay consumes a slot or the same-axis wall
/// and frame pair can be misidentified as two separate objects.
#[test]
fn corner_and_basement() {
    let floor = Tile {
        floor: true,
        diamond: true,
        ..Tile::default()
    };
    let north = Tile {
        opaque: 2,
        walls: 2,
        ..Tile::default()
    };
    let mut west = Tile {
        opaque: 1,
        walls: 1,
        ..Tile::default()
    };
    west.order.observe("WallW", "");
    let frame = Tile {
        frame: 1,
        ..Tile::default()
    };
    let trim = Tile {
        overlay: true,
        attachment: 2,
        ..Tile::default()
    };
    let pane = Tile {
        pane: 1,
        closed: true,
        attachment: 1,
        smashable: true,
        opens: true,
        window_smashed_offset: 4,
        window_open_offset: 2,
        ..Tile::default()
    };
    let sites = resolve(vec![floor, floor, north, frame, trim, pane]);
    let site = &sites[0];
    assert_eq!(site.host, [5, 0, 4, 30, 255]);
    assert_eq!(site.other, [4, 255, 4, 30, 255]);
    assert_eq!((site.ordinal, site.kind), (3, 65));
    assert_eq!(resolve(vec![floor, west, frame, pane])[0].ordinal, 2);
    assert_eq!(resolve(vec![floor, frame, trim, pane])[0].ordinal, 3);
}

/// Preserves a permanent pane's impact address without opening permissions.
///
/// # Panics
///
/// Fails on an extra frame, a mixed door or an invincible window.
#[test]
fn standalone_impact_only() {
    let mut tile = Tile {
        pane: 2,
        permanent: true,
        smashable: true,
        window_smashed_offset: 4,
        ..Tile::default()
    };
    let sites = resolve(vec![tile]);
    let site = &sites[0];
    assert_eq!((site.ordinal, site.kind), (0, 2));
    let two = resolve(vec![tile, tile]);
    assert_eq!(two.len(), 2);
    assert_eq!((two[0].ordinal, two[1].ordinal), (0, 1));
    assert_eq!((two[0].kind, two[1].kind), (2, 2));
    tile.door = 2;
    assert!(resolve(vec![tile]).is_empty());
    tile.door = 0;
    tile.special_surface = true;
    tile.window_invincible = true;
    assert_eq!(resolve(vec![tile])[0].state, 3);
}

/// Checks signed displacements and the loader's preference for removed glass.
///
/// # Errors
///
/// Propagates a rejected synthetic sprite dictionary.
///
/// # Panics
///
/// Fails on accidental activation of a map-authored destroyed pane.
#[test]
fn variant_precedence() -> Result<()> {
    let pane = Tile {
        pane: 1,
        closed: true,
        window_open_offset: 2,
        window_smashed_offset: -1,
        window_removed_offset: -1,
        ..Tile::default()
    };
    let mut tiles = HashMap::from([
        ("synthetic_1".into(), pane),
        ("synthetic_0".into(), Tile::default()),
        ("synthetic_3".into(), Tile::default()),
    ]);
    prepare(&mut tiles)?;
    let damaged = resolve(vec![tiles["synthetic_0"]]);
    assert_eq!((damaged[0].kind, damaged[0].state), (1, 2));
    assert!(resolve(vec![tiles["synthetic_3"]]).is_empty());
    Ok(())
}

/// Distinguishes a glass landing from an adjacent furniture stance and a void.
///
/// # Errors
///
/// Propagates malformed synthetic layer data.
///
/// # Panics
///
/// Fails on misplaced glass or a solid or unsupported approach.
#[test]
fn standing_and_landing() -> Result<()> {
    let cell = Cell {
        origin: [5, 4],
        min: -2,
        count: 64,
        rooms: HashMap::new(),
        tiles: vec![
            Tile {
                floor: true,
                ..Tile::default()
            },
            Tile {
                solid_trans: true,
                ..Tile::default()
            },
            Tile {
                solid: true,
                ..Tile::default()
            },
            Tile {
                window_stairs: true,
                ..Tile::default()
            },
        ],
    };
    let landing = |indices: &[u32]| {
        surface(
            &cell,
            &indices
                .iter()
                .flat_map(|i| i.to_le_bytes())
                .collect::<Vec<_>>(),
        )
    };
    assert!(!landing(&[])?.stand);
    assert!(landing(&[0])?.glass);
    assert!(landing(&[0, 1])?.stand && !landing(&[0, 1])?.glass);
    assert!(!landing(&[0, 2])?.stand && !landing(&[0, 2])?.glass);
    assert!(landing(&[3])?.stand && landing(&[3])?.glass);
    Ok(())
}
