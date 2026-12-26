//! Synthetic checks of the offline scanner, independent of installed game data.

use super::*;

/// Checks disjoint source rows and rejects aliases, duplicate packs and padding.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete source cell.
///
/// # Panics
///
/// Fails if a duplicate or out-of-range pack changes the coverage bitmap.
#[test]
fn completed_lot_cells_are_unique() -> Result<()> {
    let mut coverage: Coverage = [[0; 10]; 63];
    for cell in [[0, 0], [7, 0], [8, 0], [77, 62]] {
        mark_complete(&mut coverage, cell)?;
    }
    assert_eq!(coverage[0][..2], [129, 1]);
    assert_eq!(coverage[62][9], 32);
    let before = coverage;
    for cell in [[7, 0], [78, 0], [79, 62], [0, 63], [255, 255]] {
        assert!(mark_complete(&mut coverage, cell).is_err());
    }
    assert_eq!(coverage, before);
    Ok(())
}

/// Verifies that an ambiguous ordinal cannot produce a visual address.
///
/// # Errors
///
/// Propagates synthetic square parsing errors.
///
/// # Panics
///
/// Fails on a missing primary compartment check or an extra layer on a plant.
#[test]
fn indexed_visuals_require_uncompressed_stacks() -> Result<()> {
    let mut c = cell();
    c.tiles[0].diamond = true;
    c.tiles.extend([
        Tile {
            appearance: 1,
            movable: true,
            ..Tile::default()
        },
        Tile {
            appearance: 2,
            profile: 10,
            freezer: true,
            ..Tile::default()
        },
        Tile {
            decoration: true,
            ..Tile::default()
        },
    ]);
    assert_eq!(
        c.appearance(1, 2, &words(&[0, 2]), &[]),
        Some([41, 1, 38, 2, 1, 1])
    );
    assert_eq!(c.appearance(1, 2, &words(&[0, 4, 2]), &[]), None);
    for (fields, expected) in [
        (&[0, 3][..], Some([41, 1, 38, 2, 1, 2])),
        (&[0, 4, 3][..], None),
    ] {
        let layers = words(fields);
        let mut slots = Vec::new();
        c.square(&layers, [1, 2, 0], &mut slots)?;
        assert_eq!(c.appearance(1, 2, &layers, &slots), expected);
        assert_eq!(c.appearance(1, 2, &layers, &slots[1..]), None);
    }
    Ok(())
}

/// Encodes the signed words in `fields` in the input file's byte order.
fn words(fields: &[i32]) -> Vec<u8> {
    fields.iter().flat_map(|i| i.to_le_bytes()).collect()
}

/// Checks both ordinary door indices and excludes ambiguous stacks and multipart doors.
///
/// # Errors
///
/// Propagates synthetic property decoding failures.
///
/// # Panics
///
/// Fails on an incorrect overlay, frame or direction decision.
#[test]
fn ordinary_door_layers_and_conflicts() -> Result<()> {
    let mut c = cell();
    c.tiles[0].diamond = true;
    for fields in [
        vec![("DoorWallN", "")],
        vec![("doorFrN", ""), ("attachedN", "")],
        vec![
            ("doorN", ""),
            ("attachedN", ""),
            ("CustomName", "Door"),
            ("Material", "Door"),
            ("DoorSound", "WoodDoor"),
        ],
        vec![("WallOverlay", ""), ("attachedN", "")],
        vec![("FloorOverlay", "")],
        vec![("MoveType", "FloorRug"), ("attachedFloor", "")],
    ] {
        let mut tile = Tile::default();
        for (key, value) in fields {
            tile.property(key, value)?;
        }
        c.tiles.push(tile);
    }
    let at = |c: &Cell, fields: &[i32]| ordinary_door(c, 1, 2, &words(fields)).map(|d| d.0);
    assert_eq!(at(&c, &[0, 2, 4]), Some([41, 1, 38, 2]));
    assert_eq!(at(&c, &[0, 6, 2, 5, 3, 4, 7]), Some([41 | 128, 1, 38, 2]));
    for bad in [
        &[0, 4][..],
        &[0, 2, 3],
        &[0, 5, 2, 4],
        &[0, 2, 4, 2],
        &[0, 2, 3, 3, 4],
        &[0, 2, 4, 4],
        &[0, 2, -1],
    ] {
        assert_eq!(at(&c, bad), None);
    }
    let leaf = c.tiles[4];
    let edge = |c: &Cell| ordinary_door(c, 1, 2, &words(&[0, 2, 4])).map(|d| d.1);
    assert_eq!(edge(&c), Some(2));
    for property in ["solid", "solidtrans", "tree", "forceLocked"] {
        c.tiles[4] = leaf;
        c.tiles[4].property(property, "")?;
        assert_eq!(edge(&c), Some(0));
    }
    for (key, value) in [
        ("doorW", ""),
        ("GarageDoor", "1"),
        ("DoubleDoor", "1"),
        ("CustomName", "Fence gate"),
        ("DoorSound", "SlidingGlassDoor"),
    ] {
        c.tiles[4] = leaf;
        c.tiles[4].property(key, value)?;
        assert_eq!(at(&c, &[0, 2, 4]), None);
    }
    Ok(())
}

/// Distinguishes collision edges from anchors, solid contents and openings.
///
/// # Errors
///
/// Propagates synthetic property and ordinal decoding errors.
///
/// # Panics
///
/// Fails on a missing opaque edge or a false collision for ambiguous layers.
#[test]
fn only_definite_walls_block_access() -> Result<()> {
    let mut c = cell();
    for (key, bits) in [
        ("WallW", 1),
        ("WallN", 2),
        ("WallNW", 3),
        ("WallNTrans", 0),
        ("DoorWallW", 0),
        ("cutN", 0),
        ("solid", 0),
        ("solidtrans", 0),
    ] {
        let mut tile = Tile::default();
        tile.property(key, "")?;
        c.tiles.truncate(2);
        c.tiles.push(tile);
        assert_eq!(c.edges(&words(&[0, 2, 1]))?, bits, "{key}");
    }
    let mut wall = Tile::default();
    wall.property("WallNW", "")?;
    for key in [
        "WindowN",
        "windowW",
        "doorW",
        "DoorWallN",
        "UnbreakableWindowNW",
        "GarageDoor",
        "DoubleDoor",
        "HoppableN",
        "TallHoppableW",
    ] {
        let mut opening = Tile::default();
        opening.property(key, "")?;
        c.tiles.truncate(2);
        c.tiles.extend([wall, opening]);
        assert_eq!(c.edges(&words(&[0, 2, 3]))?, 0, "{key}");
        assert_eq!(c.edges(&words(&[0, 3, 2]))?, 0, "{key}");
    }
    assert_eq!(c.edges(&words(&[2, 1]))?, 0);
    assert!(c.edges(&words(&[0, 3, -1])).is_err());
    assert!(c.edges(&[0; 5]).is_err());
    Ok(())
}

/// Checks both ends of diagonal movement across cell boundaries and signed floors.
///
/// # Errors
///
/// Propagates unexpected extraction errors.
///
/// # Panics
///
/// Fails if a wall leaks across a floor, misses a corner or blocks an unrelated side.
#[test]
fn neighboring_edges_are_symmetric() -> Result<()> {
    let mut barriers = Barriers::default();
    let mut c = cell();
    c.origin = [1, 1];
    c.tiles.push(Tile {
        opaque: 3,
        ..Tile::default()
    });
    barriers.visit(&c, [0, 0, 255], &words(&[0, 2]))?;
    assert_eq!(barriers.mask(256, 256, 255), 0b0010_1111);
    assert_eq!(barriers.mask(255, 256, 255), 0b1001_0100);
    assert_eq!(barriers.mask(256, 255, 255), 0b1110_0000);
    assert_eq!(barriers.mask(255, 255, 255), 0b1000_0000);
    assert_eq!(barriers.mask(257, 256, 255), 0b0000_0001);
    assert_eq!(barriers.mask(256, 256, 0), 0);
    assert_eq!(barriers.mask(0, u16::MAX, 255), 0);
    assert!(barriers.visit(&c, [0, 0, 255], &words(&[0, 2])).is_err());
    Ok(())
}

/// Requires a real intact pane, a matching frame and a clear opposite square.
///
/// # Errors
///
/// Propagates synthetic property, layer or cell errors.
///
/// # Panics
///
/// Fails on an ambiguous object list, unavailable landing or wrong facing.
#[test]
fn ground_window_pairs_need_a_clear_landing() -> Result<()> {
    let mut c = cell();
    c.tiles[0].diamond = true;
    for fields in [
        &[("WindowN", "")][..],
        &[("WallOverlay", ""), ("attachedN", "")],
        &[
            ("windowN", ""),
            ("IsClosedState", ""),
            ("SmashedTileOffset", "4"),
            ("attachedN", ""),
        ],
        &[("WindowW", "")],
        &[("makeWindowInvincible", "")],
        &[("solidtrans", "")],
    ] {
        let mut tile = Tile::default();
        for &(key, value) in fields {
            tile.property(key, value)?;
        }
        c.tiles.push(tile);
    }
    let mut ground = Windows::new();
    for (x, fields) in [
        (1, &[0, 2, 3, 4][..]),
        (2, &[0, 2, 4]),
        (3, &[0, 5, 4]),
        (4, &[0, 2, 3]),
        (5, &[0, 2, 4, 6]),
        (6, &[0, 1, 2, 4]),
        (7, &[0, 2, 4]),
        (8, &[0, 2, 4]),
        (9, &[0, 2, 4, 4]),
    ] {
        ground.visit(&c, x, 20, &words(fields))?;
        if x != 7 {
            ground.visit(&c, x, 19, &words(if x == 8 { &[0, 7] } else { &[0] }))?;
        }
    }
    let mut panes = Vec::new();
    ground.finish(&mut panes, &mut Vec::new())?;
    assert_eq!(panes, [[41, 1, 38, 20, 2], [41, 2, 38, 20, 2]]);
    Ok(())
}

/// A solid bed prevents glass only on a verified opposite square.
///
/// # Errors
///
/// Propagates synthetic property, layer or cell errors.
///
/// # Panics
///
/// Fails on an inferred bed, additional objects or a second floor.
#[test]
fn bed_behind_a_west_window() -> Result<()> {
    let mut c = cell();
    c.tiles[0].diamond = true;
    for fields in [
        &[("WindowW", "")][..],
        &[("WallOverlay", ""), ("attachedW", "")],
        &[
            ("windowW", ""),
            ("IsClosedState", ""),
            ("SmashedTileOffset", "4"),
            ("attachedW", ""),
        ],
        &[("solidfloor", ""), ("FloorOverlay", "")],
        &[("bed", ""), ("solidtrans", "")],
        &[("curtainE", "")],
        &[("bed", "")],
        &[("solidtrans", "")],
    ] {
        let mut tile = Tile::default();
        for &(key, value) in fields {
            tile.property(key, value)?;
        }
        c.tiles.push(tile);
    }
    let mut ground = Windows::new();
    for (y, opposite) in [
        (1, &[0, 6, 7][..]),
        (2, &[0, 6]),
        (3, &[0, 8]),
        (4, &[0, 9]),
        (5, &[0, 6, 1]),
        (6, &[0, 6]),
    ] {
        let host = if y == 6 {
            &[0, 0, 2, 3, 4][..]
        } else {
            &[0, 5, 2, 3, 4]
        };
        ground.visit(&c, 21, y, &words(host))?;
        ground.visit(&c, 20, y, &words(opposite))?;
    }
    let mut panes = Vec::new();
    ground.finish(&mut panes, &mut Vec::new())?;
    assert_eq!(panes, [[41, 21, 38, 1, 5], [41, 21, 38, 2, 5]]);
    Ok(())
}

/// Counts an attached movable rug once and checks each obstructed side separately.
///
/// # Errors
///
/// Propagates synthetic property, layer or cell errors.
///
/// # Panics
///
/// Fails on an inferred object number, unknown obstacle or mixed stair case.
#[test]
fn pane_rugs_and_solid_furniture() -> Result<()> {
    let mut c = cell();
    c.tiles[0].diamond = true;
    for fields in [
        &[("WindowW", "")][..],
        &[("WallOverlay", ""), ("attachedW", "")],
        &[
            ("windowW", ""),
            ("IsClosedState", ""),
            ("SmashedTileOffset", "4"),
            ("attachedW", ""),
        ],
        &[
            ("MoveType", "FloorRug"),
            ("IsMoveAble", ""),
            ("attachedFloor", ""),
        ],
        &[
            ("solidtrans", ""),
            ("BlocksPlacement", ""),
            ("IsMoveAble", ""),
            ("container", "dresser"),
        ],
        &[("curtainW", "")],
        &[("solid", ""), ("IsMoveAble", ""), ("BlocksPlacement", "")],
        &[("solidtrans", "")],
        &[("stairsBN", "")],
        &[("solidfloor", ""), ("FloorOverlay", "")],
        &[("MoveType", "FloorRug"), ("IsMoveAble", "")],
    ] {
        let mut tile = Tile::default();
        for &(key, value) in fields {
            tile.property(key, value)?;
        }
        c.tiles.push(tile);
    }
    let mut ground = Windows::new();
    for (y, host, opposite) in [
        (1, &[0, 5, 2, 3, 4, 7, 6][..], &[0][..]),
        (2, &[0, 2, 4], &[0, 8]),
        (3, &[0, 2, 4, 6], &[0, 8]),
        (4, &[0, 2, 4, 9], &[0]),
        (5, &[0, 2, 4], &[0, 8, 10]),
        (6, &[0, 11, 2, 4], &[0]),
        (7, &[0, 12, 2, 4], &[0]),
        (8, &[0, 5, 5, 2, 4], &[0]),
        (9, &[0, 7, 2, 4], &[0]),
        (10, &[0, 8, 2, 4], &[0]),
        (11, &[0, 2, 4, 10], &[0]),
    ] {
        ground.visit(&c, 21, y, &words(host))?;
        ground.visit(&c, 20, y, &words(opposite))?;
    }
    assert!(ground.controls.is_empty());
    c.tiles[4].property("OpenTileOffset", "2")?;
    for (key, value) in [
        ("attachedW", ""),
        ("MoveType", "WindowObject"),
        ("IsMoveAble", ""),
    ] {
        c.tiles[7].property(key, value)?;
    }
    c.rooms.insert([23, 1, 0], 0);
    c.rooms.insert([22, 2, 0], 0);
    c.rooms.insert([23, 3, 0], 0);
    c.rooms.insert([22, 3, 0], 0);
    c.rooms.insert([23, 4, 0], 0);
    ground.visit(&c, 23, 1, &words(&[0, 5, 2, 3, 4, 7]))?;
    ground.visit(&c, 23, 2, &words(&[0, 2, 4]))?;
    ground.visit(&c, 23, 3, &words(&[0, 2, 4, 6, 7]))?;
    c.tiles[4].property("WindowLocked", "")?;
    ground.visit(&c, 23, 4, &words(&[0, 2, 4]))?;
    assert_eq!(
        ground.interiors,
        [
            ([41, 23, 38, 1], 1),
            ([41, 23, 38, 2], 2),
            ([41, 23, 38, 3], 3)
        ]
    );
    assert_eq!(
        ground.controls,
        [([41, 23, 38, 1], 2), ([41, 23, 38, 2], 1)]
    );
    let (mut original, mut extra) = (Vec::new(), Vec::new());
    ground.finish(&mut original, &mut extra)?;
    assert_eq!(original, [[41, 21, 38, 11, 1]]);
    assert_eq!(
        extra,
        [
            [41, 21, 38, 1, 1 | RUG | HOST_BLOCKED],
            [41, 21, 38, 2, 1 | OPPOSITE_BLOCKED],
            [41, 21, 38, 3, 1 | HOST_BLOCKED | OPPOSITE_BLOCKED],
            [41, 21, 38, 6, 1],
        ]
    );
    Ok(())
}

/// Verifies whole commercial panes, attached conditioners and rejected stacks.
///
/// # Errors
///
/// Propagates malformed synthetic tile properties.
///
/// # Panics
///
/// Fails if a shifted, permanently locked or obstructed pane is misclassified.
#[test]
fn facade_stacks_require_exact_properties() -> Result<()> {
    let mut c = cell();
    c.tiles[0].diamond = true;
    c.rooms.insert([12, 9, 0], 0);
    for fields in [
        &[
            ("WindowW", ""),
            ("windowW", ""),
            ("WindowLocked", ""),
            ("SmashedTileOffset", "4"),
            ("GrimeType", "FullWindow"),
            ("GlassRemovedOffset", "12"),
        ][..],
        &[("FloorOverlay", ""), ("attachedFloor", "")],
        &[("WindowW", "")],
        &[("WallOverlay", ""), ("attachedW", "")],
        &[
            ("MoveType", "WallObject"),
            ("IsMoveAble", ""),
            ("attachedW", ""),
            ("CustomName", "Conditioner"),
        ],
        &[
            ("windowW", ""),
            ("IsClosedState", ""),
            ("SmashedTileOffset", "4"),
            ("OpenTileOffset", "2"),
            ("attachedW", ""),
        ],
        &[
            ("curtainW", ""),
            ("attachedW", ""),
            ("MoveType", "WindowObject"),
            ("IsMoveAble", ""),
        ],
    ] {
        let mut tile = Tile::default();
        for &(name, value) in fields {
            tile.property(name, value)?;
        }
        c.tiles.push(tile);
    }
    let site = |c: &Cell, layers: &[i32]| facade(c, 12, 9, &words(layers));
    let shop = [41, 12, 38, 9, 1];
    assert_eq!(site(&c, &[0, 2]), Some(shop));
    assert_eq!(site(&c, &[0, 3, 2]), Some(shop));
    assert!(site(&c, &[0, 6, 2]).is_none());
    assert_eq!(site(&c, &[0, 4, 5, 6, 7, 8]), Some([41, 12, 38, 9, 29]));
    assert!(site(&c, &[0, 4, 5, 6, 6, 7]).is_none());
    assert!(site(&c, &[0, 4, 5, 6, 7, 8, 8]).is_none());
    c.tiles[6].property("solidtrans", "")?;
    assert!(site(&c, &[0, 4, 5, 6, 7]).is_none());
    c.tiles[2].property("OpenTileOffset", "2")?;
    assert!(site(&c, &[0, 2]).is_none());
    Ok(())
}

/// Creates a minimal one-level cell containing a floor and a locker.
fn cell() -> Cell {
    Cell {
        origin: [41, 38],
        min: -1,
        count: 64,
        tiles: vec![
            Tile {
                floor: true,
                ..Tile::default()
            },
            Tile {
                profile: 3,
                ..Tile::default()
            },
        ],
        rooms: HashMap::new(),
    }
}

/// A primary slot needs a declared container and an unambiguous object ordinal.
///
/// # Errors
///
/// Propagates unexpected property or placement decoding failures.
///
/// # Panics
///
/// Fails if room specialization creates loot, a decoration consumes an ordinal
/// or a crop, floor or unresolved object receives a storage address.
#[test]
fn ordinary_storage_uses_properties_and_preserves_ordinals() -> Result<()> {
    let mut c = cell();
    let position = [1, 2, 1];
    c.rooms.insert(position, 9);
    let mut ordinary = Tile::default();
    ordinary.property("container", "displaycase")?;
    ordinary.property("ContainerCapacity", "20")?;
    c.tiles.extend([
        ordinary,
        Tile {
            decoration: true,
            ..Tile::default()
        },
        Tile {
            skip: true,
            ..Tile::default()
        },
    ]);
    let mut rows = Vec::new();
    c.square(&words(&[0, 3, 2, 1]), position, &mut rows)?;
    let mut old = rows.clone();
    assert!(separate_policy(&mut old, false).is_empty());
    assert_eq!(old, [[41, 1, 38, 2, 1, 2, 0, 6, 16]]);
    assert_eq!(separate_policy(&mut rows, true), [1]);
    assert_eq!(rows, [[41, 1, 38, 2, 1, 1, 0, 6, 20], old[0]]);
    rows.clear();
    c.square(&words(&[0, 2, 4]), position, &mut rows)?;
    c.tiles[0].property("container", "plankstash")?;
    for kind in ["", "corn", "fruitbushd", "trough", "fireplace", "campfire"] {
        c.tiles[2].property("container", kind)?;
        c.square(&words(&[0, 2]), position, &mut rows)?;
    }
    assert!(rows.is_empty());
    Ok(())
}

/// Checks independent appliances and neighboring storage in object order.
///
/// # Errors
///
/// Propagates synthetic property and placement errors.
///
/// # Panics
///
/// Fails if a receiver gets storage, a specialized slot inherits room loot,
/// a strict site is widened or an ambiguous layer yields a candidate.
#[test]
fn extended_storage_disambiguates_devices() -> Result<()> {
    let mut c = cell();
    let position = [1, 2, 0];
    c.rooms.insert(position, 9);
    c.tiles[1].property("container", "counter")?;
    let mut radio = Tile::default();
    radio.property("signal", "radio")?;
    radio.property("CustomItem", "Device")?;
    c.tiles.extend([radio, Tile::default()]);
    for (name, class) in [
        ("microwave", "IsoStove"),
        ("stove", "IsoStove"),
        ("barbecue", "IsoBarbecue"),
        ("barbecuepropane", "IsoBarbecue"),
        ("woodstove", "IsoFireplace"),
    ] {
        let mut device = Tile::default();
        device.property("IsoType", class)?;
        device.property("container", name)?;
        device.property("ContainerCapacity", "15")?;
        c.tiles[3] = device;
        let layers = words(&[0, 1, 2, 3]);
        let mut out = Vec::new();
        c.square(&layers, position, &mut out)?;
        assert!(out.is_empty());
        c.storage_rows(&layers, position, &mut out, true)?;
        assert_eq!(separate_policy(&mut out, true), [3]);
        assert_eq!(
            out,
            [
                [41, 1, 38, 2, 0, 1, 0, 6, 16],
                [41, 1, 38, 2, 0, 3, 0, 6, 15]
            ]
        );
        for (key, value) in [
            ("EntityScript", "script"),
            ("CustomItem", "item"),
            ("GroupName", "Coffee"),
            ("windowN", ""),
            ("IsoType", "IsoRadio"),
            ("WallOverlay", ""),
        ] {
            out.clear();
            c.tiles[3] = device;
            c.tiles[3].property(key, value)?;
            c.storage_rows(&layers, position, &mut out, true)?;
            assert!(out.is_empty());
        }
    }
    let mut tv = Tile::default();
    tv.property("signal", "tv")?;
    tv.property("IsoType", "IsoTelevision")?;
    c.tiles[2] = tv;
    let mut out = Vec::new();
    c.storage_rows(&words(&[0, 2, 1]), position, &mut out, true)?;
    assert_eq!(out, [[41, 1, 38, 2, 0, 2, 0, UNSTOCKED | 6, 16]]);
    c.tiles[1].property("container", "fridge")?;
    c.tiles[1].property("Freezer", "")?;
    out.clear();
    c.storage_rows(&words(&[0, 1, 2]), position, &mut out, true)?;
    assert!(out.is_empty());
    Ok(())
}

/// Checks bit order, partial bytes and separation across storage row boundaries.
///
/// # Panics
///
/// Fails if the scanner loses a marker, changes its slot or exports a tag.
#[test]
fn storage_policy_crosses_byte_boundaries() {
    let mut rows = vec![[41, 1, 38, 2, 0, 1, 0, 6, 16]; 10];
    for index in [0, 7, 8] {
        rows[index][7] |= UNSTOCKED;
    }
    assert_eq!(separate_policy(&mut rows, true), [129, 1]);
    assert!(rows.iter().all(|row| row[7] == 6));
}

/// Checks priority, decorations and indices of both fridge compartments.
///
/// # Errors
///
/// Propagates unexpected property or placement decoding failures.
#[test]
fn placed_objects_determine_slot_indices() -> Result<()> {
    let mut c = cell();
    let mut fridge = Tile::default();
    for (key, value) in [
        ("container", "fridge"),
        ("ContainerCapacity", "65"),
        ("Freezer", "true"),
        ("FreezerCapacity", "20"),
    ] {
        fridge.property(key, value)?;
    }
    c.tiles.extend([
        Tile {
            walls: 1,
            ..Tile::default()
        },
        Tile {
            decoration: true,
            ..Tile::default()
        },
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
        Tile {
            anchor: true,
            ..Tile::default()
        },
        Tile {
            countertop: true,
            ..Tile::default()
        },
        fridge,
        Tile {
            freezer: true,
            cold_capacity: 30,
            ..Tile::default()
        },
    ]);
    let mut out = Vec::new();
    c.square(
        &words(&[0, 2, 3, 4, 5, 6, 7, 8, 9]),
        [109, 236, 255],
        &mut out,
    )?;
    assert_eq!(
        out,
        [
            [41, 109, 38, 236, 255, 4, 0, 10, 32],
            [41, 109, 38, 236, 255, 4, 1, 10, 20],
            [41, 109, 38, 236, 255, 5, 0, 10, 30],
        ]
    );
    Ok(())
}

/// Ensures an ambiguous layer discards only candidates from its own square.
///
/// # Errors
///
/// Propagates unexpected failures to parse in-range layer indices.
#[test]
fn ambiguous_suffix_discards_the_square() -> Result<()> {
    let mut c = cell();
    c.tiles.extend([
        Tile {
            skip: true,
            ..Tile::default()
        },
        Tile {
            overlay: true,
            attachment: 2,
            ..Tile::default()
        },
    ]);
    let mut out = Vec::new();
    c.square(&words(&[0, 1]), [1, 2, 255], &mut out)?;
    for suffix in [0, 2, 3] {
        c.square(&words(&[0, 1, suffix]), [2, 2, 255], &mut out)?;
    }
    assert_eq!(out, [[41, 1, 38, 2, 255, 1, 0, 6, 16]]);
    assert!(c.square(&words(&[0, -1]), [0, 0, 255], &mut out).is_err());
    Ok(())
}

/// Builds 1,023 empty chunks followed by a populated square in the last chunk.
fn pack() -> Vec<u8> {
    let mut bytes = b"LOTP".to_vec();
    bytes.extend(words(&[1, 1024]));
    for chunk in 0..1024 {
        bytes.extend(words(&[8204 + chunk * 8, 0]));
    }
    bytes.extend(words(&[-1, 64]).repeat(1023));
    bytes.extend(words(&[-1, 11, 3, -1, 0, 1, -1, 52]));
    bytes
}

/// Checks header-local references, clipped room hints and signed elevations.
///
/// # Errors
///
/// Propagates unexpected rejection of a complete header or pack.
#[test]
fn header_and_pack_agree_on_square_coordinates() -> Result<()> {
    let mut header = b"LOTH".to_vec();
    header.extend(words(&[1, 2]));
    header.extend(b"floor\nlocker\n");
    header.extend(words(&[8, 8, -1, -1, 1]));
    header.extend(b"gym\n");
    header.extend(words(&[-1, 1, 249, 251, 10, 10, 0]));
    let c = cell();
    let tiles = HashMap::from([("floor".into(), c.tiles[0]), ("locker".into(), c.tiles[1])]);
    let parsed = Cell::parse(&header, c.origin, &tiles)?;
    let mut out = Vec::new();
    parsed.scan(&pack(), |layers, position| {
        parsed.square(layers, position, &mut out)
    })?;
    assert_eq!(out, [[41, 249, 38, 251, 255, 1, 0, 4, 16]]);
    assert_eq!(parsed.rooms.len(), 7 * 5);
    for len in 0..header.len() {
        assert!(Cell::parse(&header[..len], c.origin, &tiles).is_err());
    }
    Ok(())
}

/// Rejects invalid offsets, incomplete chunks, excess bytes and non-progressing runs.
#[test]
fn malformed_packs_fail_before_publication() {
    let c = cell();
    let mut p = pack();
    let end = p.len();
    assert!(c.scan(&p[..end - 1], |_, _| Ok(())).is_err());
    p.push(0);
    assert!(c.scan(&p, |_, _| Ok(())).is_err());
    p.truncate(end);
    for bad in [0_i32, 65, -1] {
        p[8208..8212].copy_from_slice(&bad.to_le_bytes());
        assert!(c.scan(&p, |_, _| Ok(())).is_err());
    }
    p[8208..8212].copy_from_slice(&64_i32.to_le_bytes());
    p[12] ^= 1;
    assert!(c.scan(&p, |_, _| Ok(())).is_err());
}

/// Checks strict floor and carton selection without admitting stacks or unknown decorations.
///
/// # Errors
///
/// Propagates unexpected property decoding errors.
#[test]
fn sites_require_exact_layers_and_supported_properties() -> Result<()> {
    let mut c = cell();
    c.tiles[0].property("diamondFloor", "")?;
    let mut carton = Tile {
        carton: 3,
        ..Tile::default()
    };
    for (key, value) in [
        ("container", "cardboardbox"),
        ("ContainerCapacity", "25"),
        ("IsMoveAble", ""),
        ("solidtrans", ""),
    ] {
        carton.property(key, value)?;
    }
    c.tiles.push(carton);
    c.tiles.push(Tile {
        decoration: true,
        ..Tile::default()
    });
    let pos = [255, 10, 255];
    assert_eq!(c.site(&words(&[0]), pos), Some([41, 255, 38, 10, 255, 0]));
    assert_eq!(
        c.site(&words(&[0, 2]), pos),
        Some([41, 255, 38, 10, 255, 3])
    );
    for layers in [
        &[0, 1][..],
        &[0, 2, 2],
        &[0, 3, 2],
        &[0, 3],
        &[0, 99],
        &[2, 0],
    ] {
        assert!(c.site(&words(layers), pos).is_none());
    }
    for (key, value) in [
        ("SpriteGridPos", "0,0"),
        ("ContainerCapacity", "16"),
        ("container", "crate"),
        ("PickUpTool", "Hammer"),
    ] {
        c.tiles[2] = carton;
        c.tiles[2].property(key, value)?;
        assert!(c.site(&words(&[0, 2]), pos).is_none());
    }
    c.tiles[2] = carton;
    c.tiles[0].property("FloorHeight", "OneThird")?;
    assert!(c.site(&words(&[0]), pos).is_none());
    assert!(c.site(&words(&[0, 2]), pos).is_none());
    Ok(())
}

/// Checks street paint on candidate floors and beneath cartons as in V600 and V1158.
///
/// # Panics
///
/// Fails if markings consume a slot, obscure obstacles or allow mixed stacks.
#[test]
fn street_markings_attach_only_to_the_floor() {
    let mut c = cell();
    c.tiles[0].diamond = true;
    c.tiles.push(Tile {
        street_edge: true,
        decoration: true,
        ..Tile::default()
    });
    c.tiles.push(Tile {
        carton: 2,
        compartment: true,
        movable: true,
        profile: 6,
        capacity: 25,
        ..Tile::default()
    });
    let pos = [0, 0, 0];
    for layers in [&[0, 2][..], &[0, 2, 2]] {
        assert_eq!(c.site(&words(layers), pos), Some([41, 0, 38, 0, 0, 0]));
        let mut objects = layers.to_vec();
        objects.push(3);
        let source = words(&objects);
        assert_eq!(c.site(&source, pos), Some([41, 0, 38, 0, 0, 2]));
        let mut records = Vec::new();
        c.square(&source, pos, &mut records).unwrap();
        assert_eq!(records, [[41, 0, 38, 0, 0, 1, 0, 6, 25]]);
    }
    for layers in [
        &[2, 3][..],
        &[0, 3, 2],
        &[0, 2, 3, 3],
        &[0, 2, 1],
        &[0, 2, 2, 2],
    ] {
        assert!(c.site(&words(layers), pos).is_none());
    }
    c.tiles[2].obstructed = true;
    assert!(c.site(&words(&[0, 2, 3]), pos).is_none());
}

/// Keeps separate stationary slots for verified stacks while forbidding movement.
///
/// # Errors
///
/// Propagates unexpected property or slot decoding errors.
///
/// # Panics
///
/// Fails if a missing, mismatched or unsupported upper layer admits any slot.
#[test]
fn stacked_crates_keep_each_slot() -> Result<()> {
    let mut c = cell();
    c.tiles[0].diamond = true;
    let pos = [0, 0, 0];
    for (offset, level) in [(0, "0"), (-1, "-1"), (-2, "-2"), (-1, "-2")] {
        let mut tile = Tile {
            carton: 6,
            replacement: offset,
            ..Tile::default()
        };
        tile.property("container", "crate")?;
        tile.property("ContainerCapacity", "60")?;
        if offset == 0 {
            tile.property("IsMoveAble", "")?;
        } else {
            tile.property("StackReplaceTileOffset", level)?;
        }
        c.tiles.push(tile);
    }
    let mut out = Vec::new();
    for layers in [
        &[0, 3][..],
        &[0, 2, 4],
        &[0, 1, 3],
        &[0, 2, 5],
        &[0, 2, 3, 3],
    ] {
        c.square(&words(layers), pos, &mut out)?;
        assert!(out.is_empty());
    }
    let layers = words(&[0, 2, 3, 4]);
    c.square(&layers, pos, &mut out)?;
    assert_eq!(out, [1, 2, 3].map(|i| [41, 0, 38, 0, 0, i, 0, 6, 32]));
    assert!(c.site(&layers, pos).is_none());
    assert_eq!(c.site(&words(&[0, 2]), pos), Some([41, 0, 38, 0, 0, 6]));
    Ok(())
}

/// Requires the original face and compartment on the chest observed in W978.
///
/// # Errors
///
/// Propagates unexpected property decoding errors.
///
/// # Panics
///
/// Fails if a missing, incorrect or unrecognized face allows movement.
#[test]
fn chest_requires_the_original_face() -> Result<()> {
    let mut c = cell();
    c.tiles[0].diamond = true;
    let mut chest = Tile {
        carton: 12,
        ..Tile::default()
    };
    chest.property("IsMoveAble", "")?;
    chest.property("container", "locker")?;
    chest.property("ContainerCapacity", "10")?;
    c.tiles.push(chest);
    let layers = words(&[0, 2]);
    let pos = [0; 3];
    assert!(c.site(&layers, pos).is_none());
    for face in ["N", "E", "W", "", "SW"] {
        c.tiles[2] = chest;
        c.tiles[2].property("Facing", face)?;
        assert!(c.site(&layers, pos).is_none());
    }
    c.tiles[2] = chest;
    c.tiles[2].property("Facing", "S")?;
    assert_eq!(c.site(&layers, pos), Some([41, 0, 38, 0, 0, 12]));
    c.tiles[2].property("container", "crate")?;
    assert!(c.site(&layers, pos).is_none());
    Ok(())
}

/// Checks all eight neighbors across cell edges without wrapping world coordinates.
#[test]
fn neighbors_preserve_elevation_and_clip_to_the_world() {
    let groups = neighbors(&[[41, 255, 38, 0, 255, 1]]);
    assert_eq!(groups.values().map(HashSet::len).sum::<usize>(), 8);
    assert!(groups[&[42, 37]].contains(&[0, 255, 255]));
    assert!(!groups[&[41, 38]].contains(&[255, 0, 255]));
    let edges = neighbors(&[[0, 0, 0, 0, 0, 1], [255, 255, 255, 255, 1, 2]]);
    assert_eq!(edges.len(), 2);
    assert!(edges.values().all(|points| points.len() == 3));
}
