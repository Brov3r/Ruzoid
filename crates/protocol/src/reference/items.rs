//! Source-derived item, action and service layouts in the 88 to 151 range.
//!
//! The supported subsets are structural. An item registry and game-world
//! authority are required to decide whether an action is valid.

use super::{
    Cursor, Direction, Error,
    fields::{floats, human, item as base_item, player as actor, require, square, table},
};

/// Reads an instance identifier from `c`.
///
/// # Errors
///
/// Rejects truncation or the absent-item sentinel.
fn item(c: &mut Cursor<'_>) -> Result<(), Error> {
    require(c.i32()? != -1)
}

/// Parses one concrete container reference from `c` using sender `direction`.
///
/// # Errors
///
/// Rejects missing data, undefined containers and invalid reference fields.
fn container(c: &mut Cursor<'_>, direction: Direction) -> Result<(), Error> {
    let kind = c.u8()?;
    if matches!(kind, 7 | 8) {
        actor(c, direction)?;
        if kind == 8 {
            item(c)?;
        }
        return Ok(());
    }
    square(c)?;
    match kind {
        1 | 3 => require(c.i16()? >= 0)?,
        2 => item(c)?,
        4..=6 => {
            c.i16()?;
            require(c.i16()? >= 0)?;
            if kind == 5 {
                item(c)?;
            }
        }
        9 => {
            let count = c.u8()?;
            require(count <= 127)?;
            for _ in 0..count {
                c.i32()?;
                c.i32()?;
            }
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Parses a nonempty deletion list from `c` without allocating by its count.
///
/// # Errors
///
/// Rejects counts outside 1 to 256, truncation or absent identifiers.
fn deletions(c: &mut Cursor<'_>) -> Result<(), Error> {
    let count = c.i16()?;
    require((1..=256).contains(&count))?;
    for _ in 0..count {
        item(c)?;
    }
    Ok(())
}

/// Reads a signed list length from `c` for serialized item components.
///
/// # Errors
///
/// Rejects a missing or negative count.
fn components(c: &mut Cursor<'_>) -> Result<i8, Error> {
    let n = c.i8()?;
    require(n >= 0)?;
    Ok(n)
}

/// Reads a version-253 food extension mask and its fields from `c`.
///
/// # Errors
///
/// Rejects invalid masks, fertilized eggs and malformed conditional fields.
fn food_extension(c: &mut Cursor<'_>) -> Result<(), Error> {
    let flags = c.i32()?;
    if !(1..1 << 29).contains(&flags) || flags & (1 << 27) != 0 {
        return Err(Error::Unsupported);
    }
    for bit in 0..=28 {
        if flags & (1 << bit) == 0 {
            continue;
        }
        match bit {
            3..=6 | 16 | 19 | 23 => {}
            1 | 11 | 12 | 14 | 15 => {
                c.i32()?;
            }
            7 | 9 => {
                c.i8()?;
            }
            8 => {
                for _ in 0..components(c)? {
                    c.utf()?;
                }
            }
            10 => {
                c.utf()?;
            }
            17 => {
                c.i16()?;
            }
            26 => {
                c.i32()?;
                c.utf()?;
            }
            _ => {
                c.f32()?;
            }
        }
    }
    Ok(())
}

/// Reads a clothing mask and its conditional properties from `c`.
///
/// # Errors
///
/// Rejects unknown flags, invalid patch counts and malformed fields.
fn clothing(c: &mut Cursor<'_>) -> Result<(), Error> {
    let flags = c.u8()?;
    require(flags <= 63)?;
    if flags & 1 != 0 {
        c.utf()?;
    }
    for bit in 1..=4 {
        if flags & (1 << bit) != 0 {
            c.f32()?;
        }
    }
    if flags & 32 != 0 {
        for _ in 0..components(c)? {
            c.u8()?;
            for _ in 0..4 {
                c.i8()?;
            }
            c.boolean()?;
            c.i16()?;
        }
    }
    Ok(())
}

/// Reads weapon parts from `c` as ordinary items without subclass tails.
///
/// # Errors
///
/// Rejects invalid counts, malformed records and unsupported extensions.
fn parts(c: &mut Cursor<'_>) -> Result<(), Error> {
    for _ in 0..components(c)? {
        base_item(c)?;
    }
    Ok(())
}

/// Reads weapon save fields from `c` for a new trap.
///
/// # Errors
///
/// Rejects unknown flags, invalid properties and malformed weapon parts.
fn trap_weapon(c: &mut Cursor<'_>) -> Result<(), Error> {
    let flags = c.i32()?;
    require(flags & !0x01ff_1fff == 0)?;
    for bit in 0..=24 {
        if flags & (1 << bit) == 0 {
            continue;
        }
        match bit {
            2 | 5..=8 | 16 => {
                c.i32()?;
            }
            10 => parts(c)?,
            11 | 22 => {
                c.utf()?;
            }
            19..=21 => {}
            _ => {
                c.f32()?;
            }
        }
    }
    Ok(())
}

/// Reads a final size-delimited item from `c` for the enclosing packet `id`.
///
/// # Errors
///
/// Rejects size mismatches, unsupported masks or subclasses, incomplete
/// items, non-finite properties and absent identifiers.
fn saved_item(c: &mut Cursor<'_>, id: u16) -> Result<(), Error> {
    if usize::try_from(c.i32()?) != Ok(c.remaining()) {
        return Err(Error::Length);
    }
    base_item(c)?;
    match id {
        90 => {
            floats(c, 2)?;
            let flags = c.u8()?;
            if flags > 127 {
                return Err(Error::Unsupported);
            }
            if flags & 1 != 0 {
                floats(c, 4)?;
            }
            for bit in 1..=5 {
                if flags & (1 << bit) != 0 {
                    c.f32()?;
                }
            }
            if flags & 64 != 0 {
                food_extension(c)?;
            }
        }
        99 => clothing(c)?,
        138 => trap_weapon(c)?,
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Reads the optional food statistics block of ItemStats from `c`.
///
/// # Errors
///
/// Rejects unknown flags, missing poison power, negative ingredient
/// counts, incomplete properties, invalid strings and non-finite values.
fn food_stats(c: &mut Cursor<'_>) -> Result<(), Error> {
    let mask = c.i32()?;
    require((0..1 << 26).contains(&mask) && mask & (1 << 18) != 0)?;
    for bit in 4..=25 {
        if mask & (1 << bit) == 0 {
            continue;
        }
        match bit {
            8 => floats(c, 4)?,
            10 | 13 | 25 => {
                c.i32()?;
            }
            18 | 19 => {
                c.i8()?;
            }
            20 | 24 => {}
            22 | 23 => {
                let count = c.i8()?;
                require(count >= 0)?;
                for _ in 0..count {
                    c.utf()?;
                }
            }
            _ => {
                c.f32()?;
            }
        }
    }
    c.utf()?;
    c.f32()?;
    Ok(())
}

/// Reads item statistics for sender `direction` from `c`.
///
/// # Errors
///
/// Rejects invalid targets, unsupported fluid components and malformed properties.
fn stats(c: &mut Cursor<'_>, direction: Direction) -> Result<(), Error> {
    container(c, direction)?;
    item(c)?;
    c.i32()?;
    c.i32()?;
    c.f32()?;
    if c.boolean()? {
        let (_, tail) =
            crate::fluids::FluidContainer::prefix(c.rest).map_err(|error| match error {
                crate::fluids::Error::Length => Error::Length,
                crate::fluids::Error::Field => Error::Field,
                crate::fluids::Error::Unsupported => Error::Unsupported,
            })?;
        c.bytes(c.remaining() - tail.len())?;
    }
    c.f32()?;
    if c.boolean()? {
        food_stats(c)?;
    }
    if c.boolean()? {
        c.f32()?;
    }
    Ok(())
}

/// Reads a weapon update including attachments from `c` for sender `direction`.
///
/// # Errors
///
/// Rejects invalid references, malformed attachments or malformed
/// numbers, flags and optional table fields.
fn weapon(c: &mut Cursor<'_>, direction: Direction) -> Result<(), Error> {
    actor(c, direction)?;
    container(c, direction)?;
    item(c)?;
    for _ in 0..2 {
        require(c.i32()? >= 0)?;
        c.boolean()?;
        c.boolean()?;
    }
    floats(c, 2)?;
    for _ in 0..5 {
        c.i32()?;
    }
    floats(c, 3)?;
    parts(c)?;
    if c.boolean()? {
        table(c, 0)?;
    }
    Ok(())
}

/// Parses the construction request payload from `c` after the action header.
///
/// The supported network table contains type, optional name and named
/// constructor arguments. It uses tags distinct from ordinary mod tables.
///
/// # Errors
///
/// Rejects malformed position, strings, table shape, tags and key order.
fn build(c: &mut Cursor<'_>) -> Result<(), Error> {
    floats(c, 3)?;
    c.boolean()?;
    c.utf()?;
    let count = c.i32()?;
    require(matches!(count, 2 | 3))?;
    for key in ["Type", "Name", "Arguments"] {
        if key == "Name" && count == 2 {
            continue;
        }
        require(c.u8()? == 1 && c.utf()? == key)?;
        if key == "Arguments" {
            require(c.u8()? == 4)?;
            let n = c.i32()?;
            require((0..=128).contains(&n))?;
            for _ in 0..n {
                require(c.u8()? == 1)?;
                c.utf()?;
                match c.u8()? {
                    0 => {
                        c.i32()?;
                    }
                    1 => {
                        c.utf()?;
                    }
                    2 => {
                        c.f64()?;
                    }
                    3 => table(c, 0)?,
                    5 => {
                        c.boolean()?;
                    }
                    8 => {
                        actor(c, Direction::Server)?;
                        require(matches!(c.i8()?, -1..=3))?;
                    }
                    18 => {
                        require(!c.utf()?.is_empty())?;
                    }
                    26 => {
                        let count = c.i32()?;
                        require((0..=64).contains(&count))?;
                        for _ in 0..count {
                            require(c.u8()? == 9)?;
                            container(c, Direction::Client)?;
                        }
                    }
                    _ => return Err(Error::Unsupported),
                }
            }
        } else {
            require(c.u8()? == 1)?;
            c.utf()?;
        }
    }
    Ok(())
}

/// Reads a build or fishing action `id` from `c` for sender `direction`.
///
/// # Errors
///
/// Rejects invalid phase or actor, malformed phase data, unsupported
/// fishing flags and fish records requiring separate serialization.
fn action(c: &mut Cursor<'_>, direction: Direction, id: u16) -> Result<(), Error> {
    require(c.u8()? != 0)?;
    let state = c.u8()?;
    match (direction, state) {
        (_, 0) | (Direction::Client, 1) | (Direction::Server, 2 | 3) => {}
        _ => return Err(Error::Direction),
    }
    actor(c, direction)?;
    if state == 2 {
        require(c.i64()? >= -1)?;
    }
    if id == 123 {
        if state == 1 {
            build(c)?;
        }
    } else {
        let flags = c.u8()?;
        require(flags <= 63)?;
        if flags & 1 != 0 {
            item(c)?;
            floats(c, 3)?;
        }
        if flags & 4 != 0 && (direction != Direction::Server || c.boolean()?) {
            return Err(Error::Unsupported);
        }
        if flags & 8 != 0 {
            require(matches!(c.i32()?, 0 | 1))?;
        }
    }
    Ok(())
}

/// Reads one dead-body object ID and its required type tag from `c`.
///
/// # Errors
///
/// Rejects missing fields or a different object class.
fn corpse_id(c: &mut Cursor<'_>) -> Result<i16, Error> {
    let id = c.i16()?;
    require(c.u8()? == 4)?;
    Ok(id)
}

/// Parses a human corpse placement from `c`, checking both copies of its location and ID.
///
/// # Errors
///
/// Rejects inconsistent, malformed or truncated data, animals, descriptors,
/// inventory-bearing bodies and ragdoll transforms.
fn corpse(c: &mut Cursor<'_>) -> Result<(), Error> {
    let id = corpse_id(c)?;
    c.i16()?;
    let (x, y, z) = square(c)?;
    require(c.boolean()? && c.u8()? == 11)?;
    floats(c, 5)?;
    require((0..=8).contains(&c.i32()?))?;
    if c.boolean()? {
        table(c, 0)?;
    }
    c.boolean()?;
    c.boolean()?;
    if c.boolean()? {
        return Err(Error::Unsupported);
    }
    require(corpse_id(c)? == id && c.boolean()?)?;
    c.i32()?;
    if c.boolean()? || c.u8()? != 0 {
        return Err(Error::Unsupported);
    }
    human(c)?;
    if c.boolean()? {
        return Err(Error::Unsupported);
    }
    floats(c, 2)?;
    require(c.u8()? <= 3)?;
    c.boolean()?;
    c.f32()?;
    c.u8()?;
    c.u8()?;
    c.utf()?;
    c.utf()?;
    c.boolean()?;
    c.boolean()?;
    if c.boolean()? {
        return Err(Error::Unsupported);
    }
    require(c.i32()? == x && c.i32()? == y && c.i32()? == i32::from(z))?;
    c.i32()?;
    c.boolean()?;
    c.boolean()?;
    Ok(())
}

/// Reads one settings list from `c` with a local bound of 1024 pairs.
///
/// # Errors
///
/// Rejects invalid counts, malformed UTF-8 and incomplete records.
fn options(c: &mut Cursor<'_>) -> Result<(), Error> {
    let count = c.i32()?;
    require((0..=1024).contains(&count))?;
    for _ in 0..count {
        c.utf()?;
        c.utf()?;
    }
    Ok(())
}

/// Reads a global object command or update from `c` for sender `direction`.
///
/// # Errors
///
/// Rejects invalid slots, mismatched command tags and malformed arguments.
fn global_object(c: &mut Cursor<'_>, direction: Direction) -> Result<(), Error> {
    if direction == Direction::Client {
        require((-1..=3).contains(&c.i8()?))?;
    }
    let tag = c.u8()?;
    c.utf()?;
    match (direction, tag) {
        (Direction::Server, 1) | (Direction::Client, 2) => {
            c.utf()?;
            if c.boolean()? {
                table(c, 0)?;
            }
        }
        (Direction::Server, 3..=5) => {
            square(c)?;
            if tag != 4 {
                table(c, 0)?;
            }
        }
        _ => return Err(Error::Direction),
    }
    Ok(())
}

/// Consumes the source-derived payload for game packet `id` from `c`.
///
/// The caller checks sender `direction`, envelope size and exact exhaustion.
///
/// # Errors
///
/// Rejects unimplemented IDs, unsupported variants, invalid values and
/// truncated fields. Only a fully validated message may leave the caller.
pub(super) fn layout(id: u16, direction: Direction, c: &mut Cursor<'_>) -> Result<(), Error> {
    match id {
        88 => {
            floats(c, 2)?;
            c.boolean()?;
        }
        90 => {
            actor(c, direction)?;
            require((0.0..100.0).contains(&c.f32()?))?;
            floats(c, 5)?;
            saved_item(c, id)?;
        }
        91 => {
            require((0..=3).contains(&c.i8()?))?;
            c.f32()?;
        }
        92 => {
            actor(c, direction)?;
            corpse_id(c)?;
        }
        93 => {
            actor(c, direction)?;
            require(c.u8()? <= 7)?;
        }
        95 => {
            floats(c, 3)?;
            c.boolean()?;
        }
        96 => actor(c, direction)?,
        97 => {
            c.i16()?;
            let kind = c.u8()?;
            require(kind <= 2)?;
            if kind != 0 {
                c.boolean()?;
                floats(c, 2)?;
                if kind == 1 {
                    require(c.i32()? >= 0)?;
                    floats(c, 3)?;
                } else {
                    actor(c, Direction::Server)?;
                }
            }
        }
        98 | 148 => {
            c.utf()?;
        }
        99 => {
            c.boolean()?;
            c.i16()?;
            floats(c, 3)?;
            saved_item(c, id)?;
        }
        101 => {
            c.f32()?;
        }
        103 | 104 | 108 => {}
        107 => {
            require(c.bytes(4)? == b"SAND" && c.i32()? == 253 && c.i32()? == 6)?;
            options(c)?;
            c.utf()?;
        }
        111 => {
            c.i16()?;
            c.i16()?;
            require(c.i16()? >= 0)?;
            c.boolean()?;
        }
        112 | 115 => {
            c.utf()?;
            c.utf()?;
        }
        114 => options(c)?,
        116 => {
            c.utf()?;
            if direction == Direction::Server {
                require(c.i32()? > 0 && c.i32()? >= 0)?;
            }
        }
        119 => {
            if !matches!(c.u8()?, 4 | 6) {
                return Err(Error::Unsupported);
            }
            c.i32()?;
        }
        123 | 124 => action(c, direction, id)?,
        127 => {
            container(c, direction)?;
            item(c)?;
            require(c.boolean()?)?;
            base_item(c)?;
        }
        128 => {
            container(c, direction)?;
            deletions(c)?;
        }
        130 => {
            floats(c, 3)?;
            c.utf()?;
        }
        131 => corpse(c)?,
        133 => {
            corpse_id(c)?;
            c.i16()?;
            require(c.u8()? <= 3)?;
        }
        135 => deletions(c)?,
        136 => stats(c, direction)?,
        138 => {
            square(c)?;
            if c.boolean()? {
                actor(c, direction)?;
                saved_item(c, id)?;
            }
        }
        139 => {
            square(c)?;
            require(c.i16()? >= 0)?;
        }
        140 | 141 => {
            if id == 140 {
                actor(c, direction)?;
            } else {
                square(c)?;
            }
            item(c)?;
            if !c.boolean()? {
                require((0..24).contains(&c.i32()?) && (0..60).contains(&c.i32()?))?;
                c.i32()?;
                c.boolean()?;
            }
        }
        142 => {
            square(c)?;
            item(c)?;
            for max in [1.0, 1.0, 1.0, 360.0, 360.0, 360.0] {
                require((0.0..=max).contains(&c.f32()?))?;
            }
        }
        143 => {
            actor(c, direction)?;
            item(c)?;
            c.boolean()?;
            require(c.i32()? >= 0)?;
        }
        144 => global_object(c, direction)?,
        145 => {
            square(c)?;
            table(c, 0)?;
        }
        146 | 150 => {
            container(c, direction)?;
            if id == 150 {
                item(c)?;
            }
            table(c, 0)?;
        }
        147 => {
            c.utf()?;
            if c.boolean()? {
                table(c, 0)?;
            } else if direction == Direction::Client {
                return Err(Error::Direction);
            }
        }
        151 => weapon(c, direction)?,
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}
