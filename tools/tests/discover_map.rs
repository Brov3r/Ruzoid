//! Synthetic checks of the offline scanner, independent of installed game data.

use super::*;

/// Encodes the signed words in `fields` in the input file's byte order.
fn words(fields: &[i32]) -> Vec<u8> {
    fields.iter().flat_map(|i| i.to_le_bytes()).collect()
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
