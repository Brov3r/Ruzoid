//! Independent synthetic pack and exact-address audit checks.

use super::*;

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
