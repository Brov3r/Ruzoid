//! Shared-order stationary storage checks without a game installation.

use super::*;
use std::collections::HashMap;

/// Returns a synthetic address list for `layers` in their raw placement order.
///
/// # Errors
///
/// Propagates invalid synthetic properties and object-order failures.
fn resolve(layers: &[&[(&str, &str)]]) -> Result<Vec<Record>> {
    let mut cell = Cell {
        origin: [2, 3],
        min: 0,
        count: 64,
        tiles: Vec::new(),
        rooms: HashMap::new(),
    };
    let mut words = Vec::new();
    for (index, properties) in layers.iter().enumerate() {
        let mut tile = Tile::default();
        for &(name, value) in *properties {
            tile.property(name, value)?;
        }
        words.extend(u32::try_from(index).map_err(|_| invalid())?.to_le_bytes());
        cell.tiles.push(tile);
    }
    let mut rows = Vec::new();
    collect(&cell, &words, [4, 5, 0], &mut rows, &mut Vec::new())?;
    let mut records = Vec::new();
    merge(&mut records, rows, &[])?;
    Ok(records)
}

/// A fireplace survives its overlay flag and competes with no other ordinal.
///
/// # Errors
///
/// Propagates synthetic property and projection errors.
///
/// # Panics
///
/// Fails if a fireplace attaches to the wall, a decorative layer gains an
/// ordinal, a trough becomes generic storage or a freezer loses its sibling.
#[test]
fn independent_objects_and_compartments() -> Result<()> {
    let rows = resolve(&[
        &[("solidfloor", ""), ("diamondFloor", "")],
        &[("WallW", ""), ("cutW", "")],
        &[("FloorOverlay", "")],
        &[
            ("WallOverlay", ""),
            ("container", "fireplace"),
            ("ContainerCapacity", "20"),
        ],
        &[
            ("container", "fridge"),
            ("ContainerCapacity", "40"),
            ("Freezer", ""),
            ("FreezerCapacity", "20"),
        ],
    ])?;
    assert_eq!(
        rows,
        [
            [2, 4, 3, 5, 0, 2, 0, UNSTOCKED | 6, 20],
            [2, 4, 3, 5, 0, 3, 0, UNSTOCKED | 10, 32],
            [2, 4, 3, 5, 0, 3, 1, UNSTOCKED | 10, 20],
        ]
    );
    let rows = resolve(&[
        &[("solidfloor", "")],
        &[("Freezer", ""), ("FreezerCapacity", "30")],
        &[("container", "trough")],
        &[("container", "fruitbusha")],
        &[("container", "counter"), ("EntityScript", "")],
    ])?;
    assert_eq!(rows, [[2, 4, 3, 5, 0, 1, 0, UNSTOCKED | 10, 30]]);
    Ok(())
}

/// Ensures a custom item or a stack appearance never creates a second slot.
///
/// # Errors
///
/// Propagates synthetic property and projection errors.
///
/// # Panics
///
/// Fails if a movable item conflicts with storage on the same square.
#[test]
fn custom_item_and_stack_keep_parent_identity() -> Result<()> {
    let rows = resolve(&[
        &[("solidfloor", "")],
        &[
            ("container", "tent"),
            ("IsMoveAble", ""),
            ("CustomItem", "Tent"),
        ],
        &[("container", "crate"), ("StackReplaceTileOffset", "-2")],
    ])?;
    assert_eq!(
        rows,
        [
            [2, 4, 3, 5, 0, 1, 0, UNSTOCKED | 6, 16],
            [2, 4, 3, 5, 0, 2, 0, UNSTOCKED | 6, 16],
        ]
    );
    Ok(())
}

/// Checks stable metadata, exact identity and reserved furniture destinations.
///
/// # Errors
///
/// Propagates an unexpected rejection of a valid merged index.
///
/// # Panics
///
/// Fails on a duplicate, a missing prior address, policy replacement, a stale
/// capacity, a new occupied furniture site or partial publication on error.
#[test]
fn preserve_published_slots_and_protect_furniture() -> Result<()> {
    let prior = [2, 4, 3, 5, 0, 2, 0, 9, 16];
    let projected = [2, 4, 3, 5, 0, 2, 0, UNSTOCKED | 6, 16];
    let new = [2, 4, 3, 5, 0, 3, 0, UNSTOCKED | 6, 5];
    let site = [2, 6, 3, 5, 0, 1, 0, UNSTOCKED | 6, 5];
    let mut changed = projected;
    changed[8] = 14;
    let mut records = vec![prior];
    for candidates in [vec![projected, projected], vec![new], vec![changed]] {
        assert!(merge(&mut records, candidates, &[]).is_err());
        assert_eq!(records, [prior]);
    }
    merge(
        &mut records,
        vec![new, projected, site],
        &[[2, 6, 3, 5, 0, 0]],
    )?;
    assert_eq!(records, [prior, new]);
    let mut fireplace = changed;
    fireplace[7] |= FIRE;
    merge(&mut records, vec![fireplace, new], &[])?;
    assert_eq!(records, [changed, new]);
    Ok(())
}

/// Distinguishes an actual clothing rack from a shop's ordinary shelf.
///
/// # Errors
///
/// Propagates synthetic property or ordinal resolution failures.
///
/// # Panics
///
/// Fails if sorting or room policy changes either physical rack identity.
#[test]
fn clothing_rack_identity_survives_policy_merge() -> Result<()> {
    let mut cell = Cell {
        origin: [2, 3],
        min: 0,
        count: 64,
        tiles: Vec::new(),
        rooms: HashMap::new(),
    };
    for kind in ["shelves", "clothingrack", "clothingrack"] {
        let mut tile = Tile::default();
        tile.property("container", kind)?;
        cell.tiles.push(tile);
    }
    let mut rows = Vec::new();
    let layers = [0u32, 1, 2].map(u32::to_le_bytes);
    collect(
        &cell,
        layers.as_flattened(),
        [4, 5, 0],
        &mut rows,
        &mut Vec::new(),
    )?;
    rows.reverse();
    let mut previous = vec![[2, 4, 3, 5, 0, 0, 0, 5, 16], [2, 4, 3, 5, 0, 1, 0, 5, 16]];
    let racks = merge(&mut previous, rows, &[])?;
    assert_eq!(racks, [[0, 0, 1], [0, 0, 2]]);
    assert_eq!(previous[2][7], UNSTOCKED | 6);
    assert_eq!(previous[0][7], previous[1][7]);
    Ok(())
}

/// Resolves grid members even when only the last sprite declares a compartment.
///
/// # Errors
///
/// Propagates valid grid and cross-cell linkage failures.
///
/// # Panics
///
/// Fails if a grid accepts a hole or duplicate, points beyond its orientation
/// or infers ownership without a matching typed target on the correct level.
#[test]
fn trough_grid_owners_and_missing_targets() -> Result<()> {
    let props = |position| Properties {
        typed: true,
        movable: true,
        group: "g",
        name: "t",
        face: "N",
        position,
    };
    let mut tiles = HashMap::new();
    let mut grids = Grids::default();
    for (i, p) in ["0,0", "1,0", "2,0"].into_iter().enumerate() {
        let mut tile = Tile::default();
        if i != 1 {
            tile.property("container", "trough")?;
        }
        grids.insert(props(p), i, &mut tile)?;
        tiles.insert(format!("test_{i}"), tile);
    }
    let mut group = 0;
    grids.resolve("test", &mut group, &mut tiles)?;
    assert!(tiles["test_1"].storage_trough.is_none());
    let from = (
        [2, 255, 1, 1, 0, 1],
        tiles["test_0"].storage_trough.unwrap(),
    );
    let to = ([3, 1, 1, 1, 0, 2], tiles["test_2"].storage_trough.unwrap());
    let owner = (
        [3, 1, 1, 1, 0, 3],
        Owner::Typed {
            group: 1,
            offset: [0, 0],
        },
    );
    assert_eq!(
        links(vec![to, from], &[])?,
        [[2, 255, 1, 1, 0, 1, 2, 0], [3, 1, 1, 1, 0, 2, 0, 0]]
    );
    for others in [
        vec![],
        vec![([3, 1, 1, 1, 1, 2], to.1)],
        vec![to, owner],
        vec![(to.0, Owner::Untyped)],
        vec![(
            to.0,
            Owner::Typed {
                group: 2,
                offset: [0, 0],
            },
        )],
    ] {
        let mut candidates = vec![from];
        candidates.extend(others);
        assert_eq!(links(candidates, &[])?[0][6..], [255; 2]);
    }
    assert!(links(vec![from, from], &[]).is_err());
    assert!(links(vec![from], &[[2, 255, 1, 1, 0, 1, 0, 6, 16]]).is_err());
    for point in ["0,0", "2,0"] {
        let mut grids = Grids::default();
        grids.insert(props("0,0"), 0, tiles.get_mut("test_0").unwrap())?;
        grids.insert(props(point), 1, tiles.get_mut("test_1").unwrap())?;
        assert!(grids.resolve("test", &mut group, &mut tiles).is_err());
    }
    Ok(())
}
