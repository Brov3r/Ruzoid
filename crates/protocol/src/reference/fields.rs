//! Shared components of the source-derived layouts.
//!
//! These checks are independent of actor permissions, inventory ownership
//! and the world dictionary. The outer codec enforces global size limits.

use super::{Cursor, Direction, Error};

/// Requires a field relationship `valid` before reading dependent values.
///
/// # Errors
///
/// Returns a field error when the relationship does not hold.
pub(super) fn require(valid: bool) -> Result<(), Error> {
    valid.then_some(()).ok_or(Error::Field)
}

/// Converts a wire count `n` to a nonnegative loop bound up to `max`.
///
/// # Errors
///
/// Rejects negative values and counts above the local or format limit.
pub(super) fn count(n: impl Into<i32>, max: usize) -> Result<usize, Error> {
    usize::try_from(n.into())
        .ok()
        .filter(|n| *n <= max)
        .ok_or(Error::Length)
}

/// Reads a fixed vector of `n` finite floats from `c`.
///
/// # Errors
///
/// Rejects missing or non-finite components and excessive field counts.
pub(super) fn floats(c: &mut Cursor<'_>, n: usize) -> Result<(), Error> {
    for _ in 0..n {
        c.f32()?;
    }
    Ok(())
}

/// Reads a connection player from `c` in the sender's `direction`.
///
/// # Errors
///
/// Rejects missing fields and IDs outside the local or online range.
pub(super) fn player(c: &mut Cursor<'_>, direction: Direction) -> Result<(), Error> {
    let limit = if direction == Direction::Client {
        4
    } else {
        1024
    };
    require((0..limit).contains(&c.i16()?))
}

/// Reads a kind-dependent target reference from `c`.
///
/// # Errors
///
/// Rejects unknown object kinds and missing IDs or tile coordinates.
pub(super) fn moving_object(c: &mut Cursor<'_>) -> Result<(), Error> {
    let kind = c.u8()?;
    require(kind <= 7)?;
    c.i16()?;
    if matches!(kind, 1 | 6 | 7) {
        square(c)?;
    }
    Ok(())
}

/// Reads integer tile coordinates from `c`, returning X, Y and floor level.
///
/// # Errors
///
/// Rejects incomplete coordinates.
pub(super) fn square(c: &mut Cursor<'_>) -> Result<(i32, i32, i8), Error> {
    Ok((c.i32()?, c.i32()?, c.i8()?))
}

/// Reads a version-253 table at nesting level `depth` from `c`.
///
/// Keys are strings or numbers. Network tables requiring object references
/// are outside this shared subset. The root is at level zero.
///
/// # Errors
///
/// Rejects excessive nesting, large tables, unsupported tags and invalid fields.
pub(super) fn table(c: &mut Cursor<'_>, depth: u8) -> Result<(), Error> {
    if depth >= 8 {
        return Err(Error::Length);
    }
    for _ in 0..count(c.i32()?, 4096)? {
        for key in [true, false] {
            match c.u8()? {
                0 => {
                    c.utf()?;
                }
                1 => {
                    c.f64()?;
                }
                2 if !key => table(c, depth + 1)?,
                3 if !key => {
                    c.boolean()?;
                }
                _ => return Err(Error::Unsupported),
            }
        }
    }
    Ok(())
}

/// Reads `n` region or patch vectors in `c`, omitting empty binary fields.
///
/// # Errors
///
/// Rejects negative byte counts and truncated vectors.
fn regions(c: &mut Cursor<'_>, n: u8) -> Result<(), Error> {
    for _ in 0..n {
        let len = c.u8()?;
        if len > 127 {
            return Err(Error::Length);
        }
        if len != 0 {
            c.bytes(usize::from(len))?;
        }
    }
    Ok(())
}

/// Reads one version-253 clothing visual from `c` independently of inventory state.
///
/// # Errors
///
/// Rejects unknown flags, invalid strings and malformed patch vectors.
pub(super) fn item_visual(c: &mut Cursor<'_>) -> Result<(), Error> {
    let flags = c.u8()?;
    if flags & !31 != 0 {
        return Err(Error::Field);
    }
    for _ in 0..3 {
        c.utf()?;
    }
    if flags & 1 != 0 {
        c.bytes(3)?;
    }
    for bit in [2, 4] {
        if flags & bit != 0 {
            c.u8()?;
        }
    }
    if flags & 8 != 0 {
        c.f32()?;
    }
    if flags & 16 != 0 {
        c.utf()?;
    }
    regions(c, 6)
}

/// Reads the version-253 human appearance in `c` including attached body visuals.
///
/// # Errors
///
/// Rejects invalid masks, unsupported counts and truncated color or region data.
pub(super) fn human(c: &mut Cursor<'_>) -> Result<(), Error> {
    let flags = c.u8()?;
    if flags & !126 != 0 {
        return Err(Error::Field);
    }
    for bit in [4, 2, 8] {
        if flags & bit != 0 {
            c.bytes(3)?;
        }
    }
    for _ in 0..3 {
        c.u8()?;
    }
    for bit in [64, 16, 32] {
        if flags & bit != 0 {
            c.utf()?;
        }
    }
    regions(c, 3)?;
    let n = c.u8()?;
    if n > 127 {
        return Err(Error::Length);
    }
    for _ in 0..n {
        item_visual(c)?;
    }
    c.utf()?;
    let natural = c.u8()?;
    if natural & !6 != 0 {
        return Err(Error::Field);
    }
    for bit in [4, 2] {
        if natural & bit != 0 {
            c.bytes(3)?;
        }
    }
    Ok(())
}

/// Reads a version-253 extension mask and conditional fields from `c`.
///
/// Each set bit selects a field in save order. Flag-only bits occupy no
/// payload. The codec excludes arbitrary byte data and nested game objects.
///
/// # Errors
///
/// Rejects unknown bits, unsupported nested forms and malformed fields.
fn item_extension(c: &mut Cursor<'_>) -> Result<(), Error> {
    let mask = c.i32()?;
    require(mask > 0)?;
    for bit in 0..31 {
        if mask & (1 << bit) == 0 {
            continue;
        }
        match bit {
            0 => table(c, 0)?,
            1 | 6 | 14 | 16 | 25 => {}
            2 | 22 => {
                c.i16()?;
            }
            3 | 12 | 15 | 19 | 20 | 28 => {
                c.utf()?;
            }
            5 => {
                for _ in 0..count(c.i32()?, c.remaining())? {
                    require(c.i16()? >= 0)?;
                }
            }
            7 | 13 | 24 => {
                c.f32()?;
            }
            8 | 17 | 18 | 21 | 29 => {
                c.i32()?;
            }
            10 => {
                c.i32()?;
                c.i32()?;
            }
            11 => {
                c.u8()?;
                c.u8()?;
                c.u8()?;
            }
            30 => {
                c.f32()?;
                c.f32()?;
                c.f32()?;
            }
            _ => return Err(Error::Unsupported),
        }
    }
    Ok(())
}

/// Reads the common fields of a version-253 base item from `c`.
///
/// # Errors
///
/// Rejects invalid IDs, unknown flags, unsupported extensions and
/// truncated conditional fields. Subtype payloads are not interpreted.
pub(super) fn item(c: &mut Cursor<'_>) -> Result<(), Error> {
    require(c.i16()? >= 0 && c.i8()? == -1 && c.i32()? != -1)?;
    let flags = c.u8()?;
    if flags & !0x7f != 0 {
        return Err(Error::Unsupported);
    }
    if flags & 1 != 0 {
        c.i32()?;
    }
    if flags & 4 != 0 {
        c.u8()?;
    }
    if flags & 8 != 0 {
        item_visual(c)?;
    }
    if flags & 16 != 0 {
        require(flags & 2 != 0)?;
        for _ in 0..4 {
            c.u8()?;
        }
    }
    if flags & 32 != 0 {
        c.f32()?;
    }
    if flags & 64 != 0 {
        item_extension(c)?;
    }
    Ok(())
}

/// Reads a length-prefixed item from `c`.
///
/// # Errors
///
/// Rejects mismatched sizes, unsupported flags and invalid item data.
pub(super) fn sized_item(c: &mut Cursor<'_>) -> Result<(), Error> {
    let size = count(c.i32()?, c.remaining())?;
    let before = c.remaining();
    item(c)?;
    require(before - c.remaining() == size)
}

/// Reads version-253 compressed item groups from `c` without expanding them.
///
/// Returns the number of instances in expanded order. The 64 MiB budget
/// counts the saved record for each copy without allocating repeated data.
///
/// # Errors
///
/// Rejects invalid counts, excessive expansion and malformed items.
pub(super) fn groups(c: &mut Cursor<'_>) -> Result<usize, Error> {
    let mut total = 0;
    let mut budget = 64 * 1024 * 1024_usize;
    for _ in 0..count(c.i16()?, c.remaining())? {
        let copies = count(c.i32()?, c.remaining())?;
        require(copies > 0)?;
        let before = c.remaining();
        sized_item(c)?;
        let size = before - c.remaining() - 4;
        if size > budget / copies || copies - 1 > c.remaining() / 4 {
            return Err(Error::Length);
        }
        budget -= size * copies;
        total += copies;
        for _ in 1..copies {
            require(c.i32()? != -1)?;
        }
    }
    Ok(total)
}
