//! Independent synthetic pack and exact-address audit checks.

use super::*;

/// Verifies all eight sweep squares and a room across a cell seam.
///
/// # Errors
///
/// Propagates an unexpected synthetic header, address or stack rejection.
///
/// # Panics
///
/// Fails on acceptance of an overlapping root or an extra landing object.
#[test]
fn sweep_needs_all_eight_squares_and_indoor_destination() -> Result<()> {
    let root = [0, 254, 1, 255, 255, 11];
    let mut bad = Sweeps::default();
    assert!(bad.load(&[root, root].concat()).is_err());
    let mut sweep = Sweeps::default();
    sweep.load(&root)?;
    assert_eq!(sweep.chunks.len(), 4);
    let mut floor = Sprite {
        known: true,
        ..Sprite::default()
    };
    floor.hints.floor = true;
    floor.hints.diamond = true;
    for (i, [a, x]) in [[0, 254], [0, 255], [1, 0], [1, 1]].into_iter().enumerate() {
        let panel = Sprite {
            known: true,
            door: 2,
            segment: u8::try_from(i + 1).unwrap(),
            fence: true,
            ..Sprite::default()
        };
        sweep.inspect([a, x, 1, 255, 255], &[floor, panel], &[0, 1])?;
        sweep.inspect([a, x, 2, 0, 255], &[floor], &[0])?;
    }
    assert!(!sweep.complete());
    let mut data = 1i32.to_le_bytes().to_vec();
    data.extend(b"room\n");
    for field in [-1i32, 1, 257, 256, 1, 1, 0] {
        data.extend(field.to_le_bytes());
    }
    sweep.rooms(&mut Input(&data), [0, 1])?;
    assert!(sweep.complete());
    let mut occupied = Sweeps::default();
    occupied.load(&root)?;
    assert!(
        occupied
            .inspect([1, 1, 2, 0, 255], &[floor, floor], &[0, 1])
            .is_err()
    );
    Ok(())
}

/// Rechecks extra control bits from the raw leaf and surviving objects.
///
/// # Errors
///
/// Propagates an unexpected synthetic identity or projection error.
///
/// # Panics
///
/// Fails if forced access, incorrect strength or host obstruction is missed.
#[test]
fn supplemental_controls_use_the_actual_leaf() -> Result<()> {
    let mut gate = Sprite {
        known: true,
        door: 1,
        fence: true,
        ..Sprite::default()
    };
    gate.hints.door_hoppable = true;
    let mut obstacle = Sprite {
        known: true,
        ..Sprite::default()
    };
    obstacle.hints.solid_trans = true;
    let check = |layers: &[Sprite], high: u8| -> Result<u64> {
        let mut audit = Audit::default();
        let mut level = Level::default();
        audit
            .index
            .insert([1, 0, 2, 0, 0, 0, 0], Family::Door, high | 1)?;
        audit.site([1, 0, 2, 0, 0], layers, &mut level)?;
        Ok(level.doors.matched)
    };
    assert_eq!(check(&[gate], 192)?, 1);
    assert_eq!(check(&[gate], 64)?, 0);
    assert_eq!(check(&[gate, obstacle], 192)?, 0);
    gate.hints.door_hoppable = false;
    assert_eq!(check(&[gate], 128)?, 1);
    gate.fence = false;
    assert_eq!(check(&[gate], 64)?, 1);
    gate.hints.door_forced = true;
    assert_eq!(check(&[gate], 64)?, 0);
    Ok(())
}

/// Checks a grid seam and refuses a false link to an unrelated master.
///
/// # Errors
///
/// Propagates an unexpected synthetic site or link error.
///
/// # Panics
///
/// Fails if a passive site becomes usable storage or an invalid link passes.
#[test]
fn troughs_preserve_denominator_and_check_grid_membership() -> Result<()> {
    let mut audit = Audit::default();
    let mut level = Level::default();
    let child = [1, 255, 1, 7, 253, 0, 0];
    let master = [2, 0, 1, 7, 253, 0, 0];
    for (key, delta) in [(child, [1, 0]), (master, [0, 0])] {
        let [a, x, b, y, z, ..] = key;
        audit.index.insert(key, Family::Trough, 0)?;
        audit.index.links.insert(key, delta);
        let declared = Sprite {
            known: true,
            primary: Some(0),
            trough: Some(Trough {
                group: Some(7),
                delta,
            }),
            ..Sprite::default()
        };
        audit.site([a, x, b, y, z], &[declared], &mut level)?;
    }
    assert_eq!((level.storage.total, level.storage.matched), (2, 0));
    assert_eq!((level.troughs.total, level.troughs.matched), (2, 2));
    audit.check_troughs()?;
    audit.troughs.get_mut(&master).unwrap().group = Some(8);
    assert!(audit.check_troughs().is_err());
    audit.index.links.insert(child, [255; 2]);
    audit.check_troughs()?;
    audit.troughs.get_mut(&master).unwrap().group = None;
    assert!(audit.check_troughs().is_err());
    audit.index.links.insert(master, [254; 2]);
    audit.check_troughs()
}

/// Creates a two-level pack with a single negative-floor primary and freezer.
///
/// The other 1,023 chunks are structurally present and empty.
fn example() -> (Vec<u8>, Vec<u8>, Dictionary) {
    let mut header = b"LOTH".to_vec();
    header.extend(1i32.to_le_bytes());
    header.extend(1i32.to_le_bytes());
    header.extend(b"box\n");
    for n in [8i32, 8, -2, -1] {
        header.extend(n.to_le_bytes());
    }
    let dict = HashMap::from([(
        "box".to_owned(),
        Sprite {
            known: true,
            primary: Some(0),
            freezer: true,
            ..Sprite::default()
        },
    )]);
    let mut pack = b"LOTP".to_vec();
    pack.extend(1i32.to_le_bytes());
    pack.extend(1024i32.to_le_bytes());
    let mut data = Vec::new();
    for i in 0..1024 {
        let start = 8204 + i32::try_from(data.len()).unwrap();
        pack.extend(start.to_le_bytes());
        pack.extend(0i32.to_le_bytes());
        if i == 33 {
            for n in [-1i32, 12, 2, 0, 0, -1, 115] {
                data.extend(n.to_le_bytes());
            }
        } else {
            data.extend((-1i32).to_le_bytes());
            data.extend(128i32.to_le_bytes());
        }
    }
    pack.extend(data);
    (header, pack, dict)
}

/// Ensures the denominator survives a deliberately wrong compartment and floor.
///
/// # Errors
///
/// Propagates an unexpected synthetic index or pack rejection.
///
/// # Panics
///
/// Fails on an alias, a missing empty floor or an omitted declaration.
#[test]
fn raw_denominator_is_independent_of_index() -> Result<()> {
    let (header, pack, dict) = example();
    let mut audit = Audit::default();
    let expected = [10, 9, 20, 12, 254, 0, 1];
    let wrong = [10, 9, 20, 12, 255, 0, 0];
    audit.index.insert(expected, Family::Storage, 0)?;
    audit.index.insert(wrong, Family::Storage, 0)?;
    let (first, rows) = inspect(&mut audit, &dict, [10, 20], &header, &pack)?;
    assert_eq!((first, rows.len()), (-2, 2));
    assert_eq!((rows[0].storage.total, rows[0].storage.matched), (2, 1));
    assert_eq!((rows[1].floors, rows[1].populated), (1, 0));
    assert_eq!(
        audit.index.entries.keys().copied().collect::<Vec<_>>(),
        [wrong]
    );
    assert_eq!(audit.reasons.values().sum::<u64>(), 1);
    Ok(())
}

/// Rejects invalid offsets and run boundaries even after all objects were found.
///
/// # Panics
///
/// Fails if a short, trailing, misplaced or oversized stream is accepted.
#[test]
fn every_chunk_must_end_at_its_directory_boundary() {
    let (header, pack, dict) = example();
    let rejected =
        |data: &[u8]| inspect(&mut Audit::default(), &dict, [0, 0], &header, data).is_err();
    assert!(rejected(&pack[..pack.len() - 1]));
    let mut extra = pack.clone();
    extra.push(0);
    assert!(rejected(&extra));
    let mut shifted = pack.clone();
    shifted[20] += 1;
    assert!(rejected(&shifted));
    let mut too_many = pack;
    too_many[8208] = 129;
    assert!(rejected(&too_many));
}

/// Exercises a reordered leaf and the suppression of a crop declaration.
///
/// # Errors
///
/// Propagates an unexpected synthetic address rejection.
///
/// # Panics
///
/// Fails if the wrong orientation matches, a crop becomes loot or a late
/// wall fails to move the door index.
#[test]
fn compare_door_ordinal_and_edge_independently() -> Result<()> {
    let mut audit = Audit::default();
    let mut level = Level::default();
    let key = [1, 2, 3, 4, 0, 2, 0];
    audit.index.insert(key, Family::Door, 1)?;
    let mut stack = [
        Sprite {
            known: true,
            crop: true,
            primary: Some(0),
            ..Sprite::default()
        },
        Sprite {
            known: true,
            door: 2,
            ..Sprite::default()
        },
        Sprite {
            known: true,
            hints: Tile {
                ordered_wall: true,
                ..Tile::default()
            },
            ..Sprite::default()
        },
    ];
    audit.site([1, 2, 3, 4, 0], &stack, &mut level)?;
    assert_eq!(
        (level.crops, level.storage.total, level.doors.matched),
        (1, 0, 0)
    );
    stack[1].door = 1;
    audit.site([1, 2, 3, 4, 0], &stack, &mut level)?;
    assert_eq!((level.doors.total, level.doors.matched), (2, 1));
    assert!(audit.index.entries.is_empty());
    assert!(control(&[3], 0).is_err());
    assert!(control(&[1], 4).is_err());
    assert!(records::<7>(&[0; 6]).is_err());
    Ok(())
}

/// Checks independent ordinal shifts from wall priority and tree replacement.
///
/// # Errors
///
/// Propagates an unexpected projection failure.
///
/// # Panics
///
/// Fails if a vanished object occupies a slot or the later wall misses the door.
#[test]
fn projected_slots_are_physical() -> Result<()> {
    let normal = Sprite {
        known: true,
        ..Sprite::default()
    };
    let base = Sprite {
        hints: Tile {
            floor: true,
            diamond: true,
            ..Tile::default()
        },
        ..normal
    };
    let tree = Sprite {
        tree: true,
        ..normal
    };
    let trim = Sprite {
        hints: Tile {
            overlay: true,
            attachment: 1,
            ..Tile::default()
        },
        ..normal
    };
    let door = Sprite { door: 2, ..normal };
    let wall = Sprite {
        wall: true,
        hints: Tile {
            walls: 1,
            ..Tile::default()
        },
        ..normal
    };
    let frame = Sprite {
        hints: Tile {
            frame: 1,
            ..Tile::default()
        },
        ..normal
    };
    let stack = [
        base,
        base,
        trim,
        tree,
        door,
        tree,
        wall,
        trim,
        frame,
        normal,
        Sprite::default(),
    ];
    let ranks = projection(&stack)?;
    assert_eq!(
        &ranks[..stack.len()],
        &[
            ATTACHED, 0, 1, ATTACHED, 3, 4, 2, ATTACHED, ATTACHED, 5, ATTACHED
        ]
    );
    assert!(projection(&[normal; 256]).is_err());
    Ok(())
}

/// Checks that a wrong garage side or panel profile never matches.
///
/// # Errors
///
/// Propagates a synthetic fixture error.
///
/// # Panics
///
/// Fails on accidental acceptance of a single door or different panel.
#[test]
fn require_exact_panel_role() -> Result<()> {
    let mut audit = Audit::default();
    let mut level = Level::default();
    let mut member = Sprite {
        known: true,
        door: 2,
        ..Sprite::default()
    };
    audit
        .index
        .insert([1, 1, 2, 2, 255, 0, 0], Family::Panel, 0xb3)?;
    audit.site([1, 1, 2, 2, 255], &[member], &mut level)?;
    member.segment = 11;
    audit.site([1, 1, 2, 2, 255], &[member], &mut level)?;
    member.side = true;
    audit.site([1, 1, 2, 2, 255], &[member], &mut level)?;
    assert_eq!((level.doors.total, level.doors.matched), (3, 1));
    Ok(())
}
