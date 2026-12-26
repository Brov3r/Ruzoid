//! Source-derived construction layout checks. No class-specific capture is claimed.

use protocol::{
    login::Error,
    objects::{
        Object, SpriteId, Square,
        construction::{Barricade, Facing, Wall, WallKind},
    },
};

/// A checked full-list index on a below-ground square.
const OBJECT: Object = Object {
    square: Square {
        x: 10,
        y: 12,
        z: -1,
    },
    index: 3,
};

/// Two planks installed by builders with different Woodwork levels.
const BOARDS: Barricade = Barricade {
    object: OBJECT,
    facing: Facing::West,
    planks: [1000, 1100, 0, 0],
};

/// A pristine log wall with the default maximum hit points.
const WALL: Wall = Wall {
    object: OBJECT,
    kind: WallKind::Log,
    sprite: SpriteId(91216),
    north: false,
    max_health: 500,
    health: 500,
};

/// One special-object suffix for `OBJECT`, including both list flags.
const TAIL: [u8; 18] = [
    0, 0, 0, 10, 0, 0, 0, 12, 255, 255, 255, 255, 0, 0, 0, 3, 1, 0,
];

/// Checks class 27 and its distinct floating-point state locator.
///
/// # Errors
///
/// Propagates rejection of an intact two-plank barricade.
///
/// # Panics
///
/// Fails on a missing slot, incorrect direction, locator, enum or metal health.
#[test]
fn construction_barricade() -> Result<(), Error> {
    let status = [3, 232, 4, 76, 0, 0, 0, 0, 0, 0, 0, 0];
    for (facing, ordinal) in [
        (Facing::North, 0),
        (Facing::West, 2),
        (Facing::South, 4),
        (Facing::East, 6),
    ] {
        let board = Barricade { facing, ..BOARDS };
        let mut creation = vec![0x86, 0, 129, 1, 27, ordinal, 4];
        creation.extend(status);
        creation.extend(TAIL);
        assert_eq!(board.encode()?, creation);
        let mut change = vec![
            0x86, 0, 200, 0, 65, 32, 0, 0, 65, 64, 0, 0, 191, 128, 0, 0, 0, 0, 0, 3, 10,
        ];
        change.extend(status);
        assert_eq!(board.update()?, change);
    }
    let full = Barricade {
        planks: [1500, 1000, 900, 1],
        ..BOARDS
    };
    assert_eq!(full.update()?.len(), 33);
    Ok(())
}

/// Compares face selection, defaults and class flags with each checked script.
///
/// # Errors
///
/// Propagates unexpected save errors.
///
/// # Panics
///
/// Fails on a shifted attribute, an incorrect level or a wrong HP projection.
#[test]
fn construction_wall_faces() -> Result<(), Error> {
    for (kind, name, west, level, max, flags) in [
        (
            WallKind::Frame,
            "WoodenWallFrame",
            91236_i32,
            2,
            90_i32,
            0x0000_0040_0302_0028_u64,
        ),
        (
            WallKind::Level1,
            "WoodenWallLvl1",
            82988,
            2,
            490,
            0x0000_0040_0102_0028,
        ),
        (
            WallKind::Level2,
            "WoodenWallLvl2",
            82984,
            4,
            630,
            0x0000_0040_0102_0028,
        ),
        (
            WallKind::Level3,
            "WoodenWallLvl3",
            82968,
            6,
            770,
            0x0000_0040_0106_0028,
        ),
        (
            WallKind::Log,
            "LogWall",
            91216,
            0,
            500,
            0x0000_0040_0302_0020,
        ),
    ] {
        assert_eq!(kind.max_health(level), Some(max));
        if level > 0 {
            assert_eq!(kind.max_health(level - 1), None);
        }
        assert_eq!(kind.max_health(11), None);
        for north in [true, false] {
            let wall = Wall {
                object: OBJECT,
                kind,
                sprite: SpriteId(west + i32::from(north)),
                north,
                max_health: max,
                health: max,
            };
            let sprite = (west + i32::from(north)).to_be_bytes();
            let mut expected = vec![0x86, 0, 129, 1, 18];
            expected.extend(sprite);
            expected.extend([0x24, 8, 0, u8::try_from(name.len()).unwrap()]);
            expected.extend(name.as_bytes());
            expected.extend((flags + if north { 4 } else { 0 }).to_be_bytes());
            if max != 500 {
                expected.extend(max.to_be_bytes());
            }
            expected.extend(sprite);
            expected.extend(b"\0\x12ZombieThumpGeneric");
            expected.extend(TAIL);
            assert_eq!(wall.encode()?, expected);
        }
    }
    Ok(())
}

/// Checks an installed frame's damaged save and reliable unordered health report.
///
/// # Errors
///
/// Propagates unexpected encoding failure.
///
/// # Panics
///
/// Fails if remaining and maximum health are confused or a door action is invented.
#[test]
fn construction_wall_damage() -> Result<(), Error> {
    let wall = Wall {
        object: OBJECT,
        north: true,
        kind: WallKind::Frame,
        sprite: SpriteId(91237),
        max_health: 90,
        health: 68,
    };
    let body = wall.encode()?;
    assert_eq!(
        &body[28..44],
        &[0, 0, 0, 64, 3, 2, 0, 60, 0, 0, 0, 90, 0, 0, 0, 68]
    );
    assert_eq!(
        wall.update()?,
        [
            0x86, 0, 197, 0, 0, 0, 10, 0, 0, 0, 12, 255, 255, 255, 255, 3, 1, 0, 18, 0, 0, 0, 0, 0,
            0, 0, 0, 68, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 68, 255, 255, 0, 0,
        ]
    );
    Ok(())
}

/// Exercises invalid object addresses, health and incompatible update indices.
///
/// # Panics
///
/// Fails on admitting a removed object or a nonexistent plank slot.
#[test]
fn construction_rejects_bad_state() {
    for planks in [
        [0; 4],
        [0, 1, 0, 0],
        [1, 0, 1, 0],
        [-1, 0, 0, 0],
        [1501, 0, 0, 0],
    ] {
        let board = Barricade { planks, ..BOARDS };
        assert!(board.encode().is_err() && board.update().is_err());
    }
    for (maximum, health) in [(500, 0), (450, 300), (500, 501), (501, 500), (1050, 1000)] {
        let invalid = Wall {
            max_health: maximum,
            health,
            ..WALL
        };
        assert!(invalid.encode().is_err() && invalid.update().is_err());
    }
    for object in [
        Object {
            index: -1,
            ..OBJECT
        },
        Object {
            square: Square {
                z: 32,
                ..OBJECT.square
            },
            ..OBJECT
        },
    ] {
        let board = Barricade { object, ..BOARDS };
        let invalid = Wall { object, ..WALL };
        assert!(board.encode().is_err() && board.update().is_err());
        assert!(invalid.encode().is_err() && invalid.update().is_err());
    }
    let high = Wall {
        object: Object {
            index: 128,
            ..OBJECT
        },
        ..WALL
    };
    assert!(high.encode().is_ok() && high.update().is_err());
}
