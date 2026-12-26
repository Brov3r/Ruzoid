//! Source-derived administration, social and resource layouts for Build 42.23.0.
//!
//! These structural checks have no effect on permissions or world state.
//! See the packet pages for variant boundaries and capture gaps.

use super::{
    Cursor, Direction, Error,
    fields::{groups, item, player as actor, require as check, sized_item},
};

/// Bounds a signed `size` by the unread payload in `c`.
///
/// Each entry occupies at least one byte. The shared field budget
/// independently limits expansion across nested lists.
///
/// # Errors
///
/// Rejects negative or impossible counts before iterating.
fn count(size: impl Into<i32>, c: &Cursor<'_>) -> Result<usize, Error> {
    let n = usize::try_from(size.into()).map_err(|_| Error::Length)?;
    if n > c.remaining() {
        return Err(Error::Length);
    }
    Ok(n)
}

/// Reads `n` consecutive UTF values from `c`.
///
/// # Errors
///
/// Rejects invalid lengths, malformed text and incomplete rows.
fn texts(c: &mut Cursor<'_>, n: usize) -> Result<(), Error> {
    for _ in 0..n {
        c.utf()?;
    }
    Ok(())
}

/// Reads one nonempty identifier from `c`.
///
/// # Errors
///
/// Rejects missing, empty or malformed names.
fn name(c: &mut Cursor<'_>) -> Result<(), Error> {
    check(!c.utf()?.is_empty())
}

/// Reads an online player reference from `c`.
///
/// # Errors
///
/// Rejects missing identities and values outside the online player table.
fn online(c: &mut Cursor<'_>) -> Result<(), Error> {
    check((0..1024).contains(&c.i16()?))
}

/// Reads unique active cheat ordinals from `c`.
///
/// # Errors
///
/// Rejects duplicates, unknown settings and inconsistent counts.
fn cheats(c: &mut Cursor<'_>) -> Result<(), Error> {
    let mut seen = 0_u32;
    for _ in 0..count(c.i32()?, c)? {
        let id = c.u8()?;
        check(id < 25 && seen & (1 << id) == 0)?;
        seen |= 1 << id;
    }
    Ok(())
}

/// Reads four normalized color channels from `c`.
///
/// # Errors
///
/// Rejects incomplete or out-of-range RGBA values.
fn color(c: &mut Cursor<'_>) -> Result<(), Error> {
    for _ in 0..4 {
        check((0.0..=1.0).contains(&c.f32()?))?;
    }
    Ok(())
}

/// Reads role definitions and nine default role names from `c`.
///
/// # Errors
///
/// Rejects invalid counts, capability ordinals, colors or names.
fn roles(c: &mut Cursor<'_>) -> Result<(), Error> {
    for _ in 0..count(c.i8()?, c)? {
        name(c)?;
        c.utf()?;
        color(c)?;
        c.i32()?;
        for _ in 0..count(c.i8()?, c)? {
            check(c.u8()? < 98)?;
        }
        c.boolean()?;
    }
    texts(c, 9)
}

/// Checks directory and user-log messages with ordinal `id` from `direction` in `c`.
///
/// # Errors
///
/// Rejects missing fields, unsupported command ordinals, invalid table
/// lengths and malformed entries, without executing any operation.
fn directory(id: u16, direction: Direction, c: &mut Cursor<'_>) -> Result<(), Error> {
    match id {
        228 => {
            roles(c)?;
            for _ in 0..count(c.i32()?, c)? {
                texts(c, 4)?;
                check(c.u8()? <= 2)?;
                texts(c, 2)?;
                c.boolean()?;
                check(c.u8()? <= 2)?;
                c.i32()?;
                c.i32()?;
                c.i32()?;
                c.boolean()?;
                texts(c, 2)?;
                c.i16()?;
            }
        }
        229 => {
            c.boolean()?;
            for _ in 0..count(c.i32()?, c)? {
                texts(c, 3)?;
                c.f32()?;
                c.f32()?;
                c.f32()?;
            }
        }
        230 | 236 => {}
        231..=234 => {
            let last = match id {
                231 => 5,
                232 => 7,
                _ => 0,
            };
            check(c.u8()? <= last)?;
            name(c)?;
            c.utf()?;
        }
        235 => roles(c)?,
        237 => match c.u8()? {
            0 | 1 => name(c)?,
            2 => {
                name(c)?;
                c.utf()?;
                color(c)?;
                let n = count(c.i16()?, c)?;
                texts(c, n)?;
            }
            3 => {
                name(c)?;
                name(c)?;
            }
            4 => {
                c.i8()?;
                name(c)?;
            }
            _ => return Err(Error::Field),
        },
        238 => {
            name(c)?;
            if direction == Direction::Server {
                for _ in 0..count(c.i32()?, c)? {
                    texts(c, 5)?;
                    c.i32()?;
                }
                for _ in 0..count(c.i32()?, c)? {
                    name(c)?;
                    c.i32()?;
                }
            }
        }
        239 | 240 => texts(c, 3)?,
        241 => {
            texts(c, 2)?;
            c.i32()?;
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Reads one safehouse message with ordinal `id` from `c`.
///
/// # Errors
///
/// Rejects unknown variants, missing fields and invalid group references.
fn safehouse(id: u16, c: &mut Cursor<'_>) -> Result<(), Error> {
    match id {
        279..=285 => {
            check(c.i32()? != -1)?;
            if id != 285 {
                name(c)?;
            }
            if id <= 280 {
                name(c)?;
            }
            if matches!(id, 280 | 283) {
                c.boolean()?;
            }
        }
        286 => {
            actor(c, Direction::Client)?;
            name(c)?;
            c.f32()?;
            c.f32()?;
            c.f32()?;
        }
        288 => {
            texts(c, 2)?;
            let members = count(c.i16()?, c)?;
            texts(c, members)?;
            for _ in 0..5 {
                c.i32()?;
            }
            let respawns = count(c.i16()?, c)?;
            texts(c, respawns)?;
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Checks a population debug query or response from `direction` in `c`.
///
/// # Errors
///
/// Rejects unknown subcommands and incomplete area, cell or event tables.
fn population(direction: Direction, c: &mut Cursor<'_>) -> Result<(), Error> {
    match (direction, c.u8()?) {
        (Direction::Client, 1) => {
            c.i16()?;
        }
        (Direction::Client, 2) => {}
        (Direction::Server, 1) => {
            for _ in 0..count(c.i16()?, c)? {
                for _ in 0..4 {
                    c.i16()?;
                }
                c.f32()?;
            }
            for _ in 0..count(c.i16()?, c)? {
                for _ in 0..4 {
                    c.i16()?;
                }
            }
        }
        (Direction::Server, 2) => {
            c.i16()?;
            for _ in 0..count(c.i16()?, c)? {
                c.i16()?;
                c.i16()?;
                c.f32()?;
            }
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Reads a body-part update from `c` in ascending mask order.
///
/// # Errors
///
/// Rejects invalid players, body indices, unsupported bits and malformed values.
fn body_part(c: &mut Cursor<'_>) -> Result<(), Error> {
    online(c)?;
    check(c.u8()? < 17)?;
    let mask = c.i64()?;
    check((0..(1_i64 << 41)).contains(&mask))?;
    for bit in 0..41 {
        if mask & (1_i64 << bit) == 0 {
            continue;
        }
        match bit {
            1..=10 | 14 | 16 | 19 | 24..=26 | 28 | 30 | 32 | 38 => {
                c.boolean()?;
            }
            23 | 34 => {
                c.utf()?;
            }
            _ => {
                c.f32()?;
            }
        }
    }
    Ok(())
}

/// Reads a script item list from `c` for the supplied `direction`.
///
/// # Errors
///
/// Rejects malformed addresses, invalid groups and nonempty server lists
/// whose writer and reader use incompatible item framing.
fn item_list(c: &mut Cursor<'_>, direction: Direction) -> Result<(), Error> {
    for _ in 0..2 {
        if c.boolean()? {
            online(c)?;
        }
    }
    c.utf()?;
    if c.boolean()? {
        c.utf()?;
    }
    match direction {
        Direction::Client => groups(c).map(|_| ()),
        Direction::Server => {
            if c.i16()? == 0 {
                Ok(())
            } else {
                Err(Error::Unsupported)
            }
        }
    }
}

/// Reads an entity-level message from `c` for the supplied `direction`.
///
/// # Errors
///
/// Rejects unsupported component data, unknown operations, invalid
/// recipients and truncated occupancy references.
fn entity(c: &mut Cursor<'_>, direction: Direction) -> Result<(), Error> {
    check(c.i64()? >= 0 && (-1..1024).contains(&c.i16()?))?;
    if c.i16()? != -1 {
        return Err(Error::Unsupported);
    }
    match (c.i16()?, direction) {
        (1000, _) => {
            if c.boolean()? {
                name(c)?;
                online(c)?;
            }
        }
        (1001, Direction::Server) => {
            if c.boolean()? {
                online(c)?;
            }
            if c.i8()? != 0 {
                return Err(Error::Unsupported);
            }
        }
        (1002, Direction::Client) => {}
        (1001 | 1002, _) => return Err(Error::Direction),
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Checks a numeric fluid `id` against the built-in type table.
fn fluid_type(id: i8) -> bool {
    matches!(id, -1|1..=12|14..=24|64..=66|70..=74)
}

/// Reads a fluid container from `c` including mixture and filter records.
///
/// # Errors
///
/// Rejects invalid masks, unsupported fluid types, malformed lists and
/// filter markers inconsistent with their slots.
fn fluids(c: &mut Cursor<'_>) -> Result<(), Error> {
    let mask = c.u16()?;
    check(mask < 1024 && mask & 6 != 4)?;
    if mask & 1 != 0 {
        c.f32()?;
    }
    let instances = match mask & 6 {
        0 => 0,
        2 => {
            let n = count(c.i8()?, c)?;
            check(n >= 2)?;
            n
        }
        _ => 1,
    };
    for _ in 0..instances {
        let flags = c.u8()?;
        match flags {
            1 | 5 => check(fluid_type(c.i8()?))?,
            2 | 6 => name(c)?,
            _ => return Err(Error::Field),
        }
        if flags & 4 != 0 {
            c.u8()?;
            c.u8()?;
            c.u8()?;
        }
        c.f32()?;
    }
    for flag in [8, 16] {
        if mask & flag == 0 {
            continue;
        }
        check(c.boolean()? == (flag == 8))?;
        for _ in 0..count(c.i8()?, c)? {
            let id = c.i8()?;
            check(id == 127 || fluid_type(id))?;
        }
        let n = count(c.i8()?, c)?;
        texts(c, n)?;
        for _ in 0..count(c.i8()?, c)? {
            check((1..=12).contains(&c.u8()?))?;
        }
    }
    if mask & 128 != 0 {
        c.utf()?;
    }
    if mask & 512 != 0 {
        c.f32()?;
    }
    Ok(())
}

/// Reads the resource identity, common metadata and selected payload from `c`.
///
/// # Errors
///
/// Rejects inconsistent keys, invalid channels or energy IDs, malformed
/// item lists, separate flag stores and unknown resource types.
fn resource(c: &mut Cursor<'_>) -> Result<(), Error> {
    check(c.i64()? >= 0)?;
    let key = c.utf()?;
    let flags = c.u8()?;
    if flags & !7 != 0 {
        return Err(Error::Unsupported);
    }
    check(!key.is_empty() && c.utf()? == key)?;
    let kind = c.u8()?;
    check((1..=3).contains(&c.u8()?))?;
    if flags & 2 != 0 {
        c.f64()?;
    }
    if flags & 4 != 0 {
        check((1..=8).contains(&c.u8()?))?;
    }
    match kind {
        1 => {
            c.f32()?;
            c.boolean()?;
            groups(c)?;
        }
        2 => fluids(c)?,
        3 => {
            if c.boolean()? {
                if c.boolean()? {
                    name(c)?;
                } else {
                    check(matches!(c.i8()?, -1 | 1..=4 | 126))?;
                }
            }
            c.f32()?;
            c.f32()?;
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Reads a debug removal target and item IDs from `c`.
///
/// # Errors
///
/// Rejects unsupported container variants, invalid slots and incomplete
/// coordinate, container or instance lists.
fn removal(c: &mut Cursor<'_>) -> Result<(), Error> {
    let kind = c.u8()?;
    if matches!(kind, 7 | 8) {
        actor(c, Direction::Client)?;
        if kind == 8 {
            c.i32()?;
        }
    } else {
        c.i32()?;
        c.i32()?;
        c.i8()?;
        match kind {
            1 | 3 => {
                c.i16()?;
            }
            2 => {
                c.i32()?;
            }
            4..=6 => {
                c.i16()?;
                c.i16()?;
                if kind == 5 {
                    c.i32()?;
                }
            }
            9 => {
                for _ in 0..count(c.i8()?, c)? {
                    c.i32()?;
                    c.i32()?;
                }
            }
            _ => return Err(Error::Unsupported),
        }
    }
    for _ in 0..count(c.i16()?, c)? {
        c.i32()?;
    }
    Ok(())
}

/// Reads inventory inspection and editor messages from `c`.
///
/// The supplied `id` and sender `direction` select the target and row format.
///
/// # Errors
///
/// Rejects unknown layouts, invalid selectors, malformed item data and
/// missing inspection fields.
fn inspection(id: u16, direction: Direction, c: &mut Cursor<'_>) -> Result<(), Error> {
    if id == 221 {
        check((-1..1024).contains(&c.i16()?))?;
        name(c)?;
        if direction == Direction::Server {
            let rows = count(c.i32()?, c)?;
            c.f32()?;
            c.f32()?;
            for _ in 0..rows {
                texts(c, 2)?;
                c.i64()?;
                c.i64()?;
                c.boolean()?;
                c.f32()?;
                c.i32()?;
                texts(c, 2)?;
                c.boolean()?;
            }
        }
        return Ok(());
    }
    online(c)?;
    match id {
        220 => {
            if c.i16()? != 1 {
                return Err(Error::Unsupported);
            }
            item(c)?;
        }
        224 => {
            actor(c, Direction::Client)?;
            if c.boolean()? {
                name(c)?;
            } else {
                c.i32()?;
            }
        }
        225 => {
            c.i32()?;
        }
        226 => sized_item(c)?,
        227 => {
            texts(c, 5)?;
            check(c.u8()? < 8)?;
            c.i32()?;
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Checks a source-derived layout with ordinal `id` and sender `direction`.
///
/// The caller checks static directions and requires exhaustion of `c`.
/// This only records the parsed fields. It does not authorize or apply actions.
///
/// # Errors
///
/// Rejects unsupported IDs and variants, inconsistent counts, truncated
/// fields, invalid selectors and messages exceeding the shared field budget.
pub(super) fn layout(id: u16, direction: Direction, c: &mut Cursor<'_>) -> Result<(), Error> {
    match id {
        220 | 221 | 224..=227 => inspection(id, direction, c)?,
        222 | 303 => {
            actor(c, direction)?;
            cheats(c)?;
        }
        228..=241 => directory(id, direction, c)?,
        242 | 291 => {
            if id == 291 {
                c.u8()?;
            }
            c.i32()?;
            c.i32()?;
            c.i32()?;
        }
        243 => {
            texts(c, 2)?;
            for _ in 0..6 {
                c.i32()?;
            }
        }
        244 => {
            if c.boolean()? {
                let addition = c.boolean()?;
                c.f64()?;
                if addition {
                    c.i32()?;
                    c.i32()?;
                    c.i32()?;
                    for _ in 0..2 {
                        check((0..=200).contains(&c.i32()?))?;
                    }
                    check(c.utf()? == "AnimalZone")?;
                    c.utf()?;
                    c.i32()?;
                }
            } else {
                c.i32()?;
                c.i32()?;
                c.i32()?;
                c.utf()?;
                c.i32()?;
            }
        }
        247 | 248 | 250 => {
            name(c)?;
            name(c)?;
        }
        251 | 278 => name(c)?,
        254 => {
            actor(c, direction)?;
            c.boolean()?;
            c.boolean()?;
        }
        256 => {
            name(c)?;
            c.i32()?;
        }
        258 => {
            c.i32()?;
        }
        259 | 260 => {
            if direction == Direction::Server {
                for _ in 0..count(c.i32()?, c)? {
                    texts(c, if id == 259 { 3 } else { 2 })?;
                }
            }
        }
        261..=266 => {
            actor(c, direction)?;
            online(c)?;
            match (id, direction) {
                (266, _) => check(c.u8()? <= 3)?,
                (264, Direction::Server) => sized_item(c)?,
                (264 | 265, _) => {
                    c.i32()?;
                }
                _ => {}
            }
        }
        267 | 268 => {
            c.i32()?;
            name(c)?;
            check((0..=6).contains(&c.i32()?))?;
            if id == 268 {
                c.i64()?;
            }
        }
        271 => {
            c.i32()?;
            check((0..=8).contains(&c.i32()?))?;
        }
        276 => {
            c.i16()?;
        }
        279..=286 | 288 => safehouse(id, c)?,
        289 => {
            check((3..=5).contains(&c.u8()?))?;
            c.i16()?;
            c.i16()?;
        }
        290 => population(direction, c)?,
        296 => {
            c.boolean()?;
        }
        298 => body_part(c)?,
        299 => {
            c.f32()?;
            c.f32()?;
            c.f32()?;
            check(matches!(c.i32()?, 0 | 1))?;
            name(c)?;
        }
        300 => item_list(c, direction)?,
        301 => entity(c, direction)?,
        302 => resource(c)?,
        305 => removal(c)?,
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}
