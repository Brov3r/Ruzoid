//! Independent tests of tile composition and compact terrain strip boundaries.

use super::*;

/// Creates a single sprite using the real TDEF flag interpretation.
///
/// # Errors
///
/// Propagates an invalid synthetic property.
fn sprite(keys: &[&str]) -> Result<Tile> {
    let mut tile = Tile::default();
    for key in keys {
        tile.property(key, "")?;
    }
    Ok(tile)
}

/// Checks mutable apertures, independent wall segments and diagonal posts.
///
/// # Errors
///
/// Propagates unexpected synthetic loader errors.
///
/// # Panics
///
/// Fails on a permanently blocked doorway or a lost static obstruction.
#[test]
fn separate_openings_and_fixed_walls() -> Result<()> {
    let base = sprite(&["solidfloor", "diamondFloor"])?;
    let cut = sprite(&["DoorWallN"])?;
    let door = sprite(&["doorN", "WallN", "HoppableN"])?;
    let post = sprite(&["WallSE"])?;
    let pane = sprite(&["WindowW", "windowW"])?;
    let wall = sprite(&["WallWTrans"])?;
    let fence = sprite(&["HoppableW", "WallW"])?;
    assert_eq!(project(&[base, cut])?, FLOOR);
    assert_eq!(project(&[base, cut, door])?, FLOOR | DOOR_NORTH);
    let vertical = sprite(&["WallW"])?;
    let horizontal = sprite(&["WallN"])?;
    assert_eq!(
        project(&[base, vertical, door])?,
        FLOOR | WEST | CUT_WEST | DOOR_NORTH
    );
    assert_eq!(
        project(&[base, horizontal, door])?,
        FLOOR | NORTH | CUT_NORTH | DOOR_NORTH
    );
    assert_eq!(project(&[base, post])?, FLOOR | SOUTHEAST);
    assert_eq!(project(&[base, pane])?, FLOOR | WINDOW_WEST | CUT_WEST);
    assert_eq!(project(&[base, wall])?, FLOOR | WEST | CUT_WEST);
    assert_eq!(project(&[base, fence])?, FLOOR | HOPPABLE_WEST | CUT_WEST);
    assert_eq!(project(&[base, fence, wall])?, FLOOR | WEST | CUT_WEST);
    Ok(())
}

/// Verifies bridge support and independently blocking transparent objects.
///
/// # Errors
///
/// Propagates an unexpected synthetic projection rejection.
///
/// # Panics
///
/// Fails on a submerged floor treated as open or lost stair support.
#[test]
fn bridges_stairs_and_trees() -> Result<()> {
    let water = sprite(&["solidfloor", "solidtrans", "water"])?;
    let bridge = sprite(&["solidfloor"])?;
    let table = sprite(&["solidtrans"])?;
    assert_eq!(project(&[water])?, FLOOR | WATER | SOLID_TRANS);
    assert_eq!(project(&[water, bridge])?, FLOOR);
    assert_eq!(
        project(&[water, bridge, table])?,
        FLOOR | WATER | SOLID_TRANS
    );
    assert_eq!(project(&[sprite(&["stairsTW"])?])?, FLOOR | (6 << STAIRS));
    assert_eq!(project(&[sprite(&["stairsMN"])?])?, FLOOR | (3 << STAIRS));
    assert_eq!(project(&[sprite(&["tree", "solid"])?])?, TREE | SOLID);
    assert_eq!(project(&[sprite(&["tree"])?])?, TREE);
    assert_eq!(project(&[sprite(&["SlopedSurfaceDirection"])?])?, UNKNOWN);
    Ok(())
}

/// Exercises the complete selector range and mixed chunk representations.
///
/// # Errors
///
/// Propagates a failed compact representation.
///
/// # Panics
///
/// Fails on a wrong displacement, mask, palette, sparse exception or literal.
#[test]
fn checked_chunks() -> Result<()> {
    let mut body = Vec::new();
    let mut dictionary = Dictionary::default();
    let mut verify = |words: Chunk| -> Result<()> {
        let code = encode(&words, &mut body, &mut dictionary)?;
        let mut table = [0u8; TABLE_BYTES];
        dictionary.write(&mut table)?;
        for (i, &word) in (0u8..).zip(&words) {
            assert_eq!(chunk(&table, code, &body, i), Some(word));
        }
        assert!(chunk(&table, code, &body, 64).is_none());
        if !body.is_empty() {
            assert!(chunk(&table, code, &body[1..], 0).is_none());
        }
        Ok(())
    };
    for common in COMMON {
        for count in 0..=64 {
            let mut cells = [FLOOR; 64];
            cells[..count].fill(common);
            verify(cells)?;
        }
    }
    for count in 1u32..=64 {
        verify(std::array::from_fn(|i| {
            (u32::try_from(i).unwrap() % count) * 4097 + 91
        }))?;
    }
    for hard in 1usize..=25 {
        for soft in 1usize..=25 {
            let mut cells = [FLOOR; 64];
            for n in 0..hard + soft {
                cells[n * 13 % 64] = if n < hard { COMMON[2] } else { COMMON[3] };
            }
            verify(cells)?;
        }
    }
    assert!(chunk(&[], 63, &[], 0).is_none());
    assert!(chunk(&[], 64, &[0], 0).is_none());
    assert!(chunk(&[], 5, &[64], 0).is_none());
    assert!(lookup(&[0; 16], [1, 1, 1]).is_none());
    Ok(())
}
