//! Independent tests of ownership filters and count encoding.

use super::*;

/// Applies real property handling to synthetic `keys`.
///
/// # Panics
///
/// Fails if a synthetic flag cannot be classified.
fn layer(keys: &[&str]) -> Tile {
    let mut tile = Tile::default();
    for &key in keys {
        tile.property(key, "").unwrap();
    }
    tile
}

/// Differentiates merged decoration, changing object order, specialty
/// structures and the two axes of an ordinary wall.
///
/// # Errors
///
/// Propagates an unexpected source classification rejection.
///
/// # Panics
///
/// Fails on unsafe ownership or a missed independent wall.
#[test]
fn wall_ownership() -> Result<()> {
    let floor = layer(&["solidfloor", "diamondFloor"]);
    let west = layer(&["wall", "WallW", "BurntTile"]);
    let north = layer(&["wall", "WallN", "IsPaintable"]);
    let trim = layer(&["WallOverlay", "attachedW"]);
    assert_eq!(classify(&[floor, west])?, WALL_WEST);
    assert_eq!(classify(&[floor, north])?, WALL_NORTH);
    assert_eq!(
        classify(&[floor, layer(&["FloorOverlay"]), west, trim])?,
        WALL_WEST
    );
    assert_eq!(classify(&[floor, north, trim])?, 3);
    assert_eq!(classify(&[floor, west, layer(&["attachedW"])])?, 3);
    assert_eq!(classify(&[floor, west, layer(&["windowW"])])?, 3);
    assert_eq!(classify(&[floor, west, layer(&["WindowW"])])?, 2);
    for keys in [
        &["DoorWallN", "wall"][..],
        &["WallW", "wall", "HoppableW"],
        &["WallW", "wall", "CornerNorthWall"],
        &["WallW", "wall", "WallN"],
        &["WallW", "wall", "GarageDoor"],
        &["WallW", "wall", "attachedN"],
        &["WallNW", "wall"],
        &["WallWTrans", "wall"],
        &["cutW", "collideW"],
    ] {
        assert_eq!(classify(&[floor, layer(keys)])?, 2, "{keys:?}");
    }
    assert_eq!(
        classify(&[floor, layer(&["SlopedSurfaceDirection"])])?,
        UNKNOWN
    );
    assert!(classify(&[Tile::default(); 11]).is_err());
    Ok(())
}

/// Exercises every subset size, sparse and dense exception lists and
/// malformed chunk lengths without accessing a client installation.
///
/// # Errors
///
/// Propagates encoding rejection of supported source values.
///
/// # Panics
///
/// Fails on a differing decoded slot or acceptance of invalid data.
#[test]
fn count_encodings() -> Result<()> {
    let check = |values: [u8; 64]| -> Result<()> {
        let mut bytes = Vec::new();
        let tag = encode(&values, &mut bytes)?;
        for (i, value) in (0u8..).zip(values) {
            assert_eq!(codec::chunk(tag, &bytes, i), Some(value));
        }
        assert_eq!(codec::chunk(tag, &bytes, 64), None);
        if !bytes.is_empty() {
            assert_eq!(codec::chunk(tag, &bytes[1..], 0), None);
        }
        bytes.push(0);
        assert_eq!(codec::chunk(tag, &bytes, 0), None);
        Ok(())
    };
    for base in 0..=2 {
        for n in 0..=64 {
            for alternate in [0, 1, 2, 3, 10, WALL_WEST, WALL_NORTH, UNKNOWN] {
                check(std::array::from_fn(|i| {
                    if i * 19 % 64 < n { alternate } else { base }
                }))?;
            }
            check(std::array::from_fn(|i| {
                let v = i * 19 % 64;
                u8::try_from(if v < n { 3 + v % 10 } else { v % 3 }).unwrap()
            }))?;
        }
    }
    assert!(encode(&[14; 64], &mut Vec::new()).is_err());
    assert_eq!(codec::chunk(230, &[], 0), None);
    Ok(())
}

/// Verifies every slot across dense and sparse groups, signed levels,
/// source cell corners, out-of-map probes and truncated directories.
///
/// # Errors
///
/// Propagates failed packing or invalid synthetic addresses.
///
/// # Panics
///
/// Fails if the production reader loses an initial count.
#[test]
fn ordered_levels_and_sparse_groups() -> Result<()> {
    let cell = Cell {
        origin: [1, 2],
        min: -2,
        count: 2 * 64,
        tiles: Vec::new(),
        rooms: Default::default(),
    };
    let mut planes = vec![[[[0u8; 64]; 64]; 16]; 2];
    let expected = |x: u8, y: u8, z: i8| {
        if (z == -2 && x < 128) || (x.is_multiple_of(33) && y.is_multiple_of(9)) {
            (x ^ y) % 11
        } else {
            u8::from(z == -1)
        }
    };
    for z in -2i8..=-1 {
        for x in 0..=u8::MAX {
            for y in 0..=u8::MAX {
                *at(&mut planes, cell.min, [x, y, z.to_be_bytes()[0]]).ok_or_else(invalid)? =
                    expected(x, y, z);
            }
        }
    }
    let mut out = MAGIC.to_vec();
    out.resize(4 + CELLS[0] * CELLS[1] * 4, 0);
    pack(&mut out, &cell, &planes)?;
    for z in -2i8..=-1 {
        for x in 0..=u8::MAX {
            for y in 0..=u8::MAX {
                let world = [256 + i32::from(x), 512 + i32::from(y), i32::from(z)];
                assert_eq!(codec::lookup(&out, world), Some(expected(x, y, z)));
            }
        }
    }
    for p in [
        [255, 512, -1],
        [256, 511, -1],
        [256, 512, 0],
        [256, 512, -3],
        [512, 512, -1],
    ] {
        assert_eq!(codec::lookup(&out, p), None);
    }
    for n in 0..64 {
        assert_eq!(codec::lookup(&out[..n], [256, 512, -1]), None);
    }
    Ok(())
}
