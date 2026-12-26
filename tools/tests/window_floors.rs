//! Signed layer, corner wall and permanent pane loader checks.

use super::*;

/// Resolves a synthetic layer list crossing the west edge of a cell.
fn resolve(tiles: Vec<Tile>) -> Option<Candidate> {
    let layers: Vec<u8> = (0..u32::try_from(tiles.len()).ok()?)
        .flat_map(u32::to_le_bytes)
        .collect();
    let cell = Cell {
        origin: [5, 4],
        min: -2,
        count: 64,
        rooms: HashMap::new(),
        tiles,
    };
    candidate(&cell, [0, 30, 255], &layers)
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
    let west = Tile {
        opaque: 1,
        walls: 1,
        ..Tile::default()
    };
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
        ..Tile::default()
    };
    let site = resolve(vec![floor, floor, north, frame, trim, pane]).unwrap();
    assert_eq!(site.host, [5, 0, 4, 30, 255]);
    assert_eq!(site.other, [4, 255, 4, 30, 255]);
    assert_eq!((site.ordinal, site.kind), (3, 65));
    assert!(resolve(vec![floor, west, frame, pane]).is_none());
    assert!(resolve(vec![floor, frame, trim, pane]).is_none());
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
        ..Tile::default()
    };
    let site = resolve(vec![tile]).unwrap();
    assert_eq!((site.ordinal, site.kind), (0, 2));
    assert!(resolve(vec![tile, tile]).is_none());
    tile.door = 2;
    assert!(resolve(vec![tile]).is_none());
    tile.door = 0;
    tile.special_surface = true;
    assert!(resolve(vec![tile]).is_none());
}
