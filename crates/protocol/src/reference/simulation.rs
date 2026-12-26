//! Source-derived combat, effects, weather and spatial updates for Build 42.23.0.
//!
//! Strike subtypes are valid only inside a player attack. No reader looks up
//! a live object or applies the proposed damage or scripted command.

use super::{
    Cursor, Direction, Error,
    fields::{count, floats, human, item_visual, moving_object as moving, player, square, table},
};
use crate::connected::{BareHandsId, OnlineId};

/// Reads the four west garage parts from `c`, starting at `root` and `index`.
///
/// # Errors
///
/// Rejects other layouts, mismatched roots, repeated or disconnected parts,
/// a return to the previous side after changing direction, and truncation.
fn garage(c: &mut Cursor<'_>, root: [i32; 3], index: i8) -> Result<(), Error> {
    if c.u8()? != 4 {
        return Err(Error::Unsupported);
    }
    let [x, y, z] = root;
    let (mut low, mut high) = (y, y);
    for part in 0..4 {
        if c.u8()? != 1 || c.i16()? != i16::from(index) || c.i32()? != x {
            return Err(Error::Field);
        }
        let next = c.i32()?;
        if !(0..65536).contains(&next) || i32::from(c.i8()?) != z {
            return Err(Error::Field);
        }
        match part {
            0 if next == y => {}
            0 => return Err(Error::Field),
            _ if low == y && next == high + 1 => high = next,
            _ if next == low - 1 => low = next,
            _ => return Err(Error::Field),
        }
    }
    Ok(())
}

/// Checks a primary-slot shove report against the assigned `actor` and `hands`.
///
/// The complete client `body` gives either a zero-count collision check
/// (`None`) or a single miss (`Some` with X, Y and floor in tiles). The
/// check alone establishes no result. Callers must verify session ownership,
/// equipped items and any square against current world state.
///
/// # Errors
///
/// Rejects all but the captured forms, including other flags, targets,
/// damage, inconsistent identities and fractional square coordinates.
///
/// # Examples
///
/// ```
/// use protocol::{connected::{BareHandsId, OnlineId}, reference::empty_shove};
/// let check = [0x86, 0, 173, 0, 0, 255, 255, 255, 254, 0, 0, 0, 0, 0, 2];
/// assert_eq!(empty_shove(&check, OnlineId(0), BareHandsId(-2))?, None);
/// # Ok::<(), protocol::reference::Error>(())
/// ```
pub fn empty_shove(
    body: &[u8],
    actor: OnlineId,
    hands: BareHandsId,
) -> Result<Option<[f32; 3]>, Error> {
    use super::Value::{Bool, F32, I16, I32, U8, Utf};
    match body {
        [0x86, 0, 173, ..] if body.len() == 15 => {}
        [0x86, 0, 152, ..] if body.len() == 94 => {}
        [0x86, 0, 152 | 173, ..] => return Err(Error::Length),
        _ => return Err(Error::Unsupported),
    }
    let fields = super::decode(body, Direction::Client)?;
    let [I16(0), I32(weapon), report @ ..] = fields.as_slice() else {
        return Err(Error::Field);
    };
    if *weapon != hands.0 {
        return Err(Error::Field);
    }
    if matches!(report, [I32(0), I16(2)]) {
        return Ok(None);
    }
    let [strike @ .., F32(x), F32(y), F32(z)] = report else {
        return Err(Error::Field);
    };
    let square = [*x, *y, *z];
    if square.iter().any(|v| v.fract() != 0.0) {
        return Err(Error::Field);
    }
    let expected = [
        // One square strike from this player, with no character reactions.
        U8(1),
        I32(153),
        I16(actor.0),
        U8(1),
        I16(0),
        Utf(""),
        Utf(""),
        Utf(""),
        // Shoving, no charge or aiming, observed combat speed, miss, bare hands.
        I16(2),
        F32(0.0),
        F32(0.0),
        F32(0.8),
        U8(8),
        U8(9),
        // No ground target, charge delta, recoil delay or hit candidates.
        U8(0),
        I16(0),
        F32(0.0),
        I32(0),
        U8(0),
        U8(0),
        U8(0),
        // One zero Hit even though the collision check counted no targets.
        I32(hands.0),
        U8(1),
        F32(0.0),
        F32(0.0),
        F32(0.0),
        U8(0),
        Bool(false),
        Bool(false),
        Bool(false),
        Bool(false),
        F32(0.0),
        // No tracers.
        U8(0),
    ];
    if strike != expected {
        return Err(Error::Field);
    }
    Ok(Some(square))
}

/// Reads a stationary object in `c`, accepting a null window when `optional`.
///
/// # Errors
///
/// Rejects a missing required object, unknown tag or partial locator.
fn object(c: &mut Cursor<'_>, optional: bool) -> Result<(), Error> {
    match c.u8()? {
        0 if optional => Ok(()),
        1 => {
            c.i16()?;
            square(c)?;
            Ok(())
        }
        _ => Err(Error::Field),
    }
}

/// Reads a signed list size written by the combat serializers into `c`.
///
/// # Errors
///
/// Rejects a missing count or more than 100 elements.
fn combat_count(c: &mut Cursor<'_>) -> Result<u8, Error> {
    let n = c.u8()?;
    if n > 100 {
        return Err(Error::Length);
    }
    Ok(n)
}

/// Validates the shared reactions and subtype data of a hit character in `c`.
///
/// A `zombie` has attack strings in place of the player attack geometry.
///
/// # Errors
///
/// Rejects inconsistent actor types, unknown attack types and invalid lists.
fn character(c: &mut Cursor<'_>, zombie: bool) -> Result<(), Error> {
    c.i16()?;
    if c.u8()? != if zombie { 2 } else { 1 } {
        return Err(Error::Field);
    }
    c.i16()?;
    for _ in 0..3 {
        c.utf()?;
    }
    c.i16()?;
    if zombie {
        c.utf()?;
        c.utf()?;
        return Ok(());
    }
    floats(c, 3)?;
    if c.u8()? > 15 {
        return Err(Error::Field);
    }
    c.u8()?;
    moving(c)?;
    c.f32()?;
    c.i32()?;
    for _ in 0..3 {
        for _ in 0..combat_count(c)? {
            moving(c)?;
            object(c, true)?;
            floats(c, 5)?;
            c.i32()?;
        }
    }
    Ok(())
}

/// Reads physical force, direction, flags and damage from `c`.
///
/// # Errors
///
/// Rejects incomplete records, non-finite components and invalid flags.
fn damage(c: &mut Cursor<'_>) -> Result<(), Error> {
    floats(c, 3)?;
    c.u8()?;
    for _ in 0..4 {
        c.boolean()?;
    }
    c.f32()?;
    Ok(())
}

/// Validates one nested strike in `c` against the outer `weapon`.
///
/// # Errors
///
/// Rejects unrecognized subtypes, weapon substitution and malformed subrecords.
fn strike(c: &mut Cursor<'_>, weapon: i32) -> Result<(), Error> {
    let kind = c.i32()?;
    if !(153..=158).contains(&kind) {
        return Err(Error::Unsupported);
    }
    character(c, false)?;
    if c.i32()? != weapon {
        return Err(Error::Field);
    }
    for _ in 0..combat_count(c)? {
        damage(c)?;
    }
    for _ in 0..combat_count(c)? {
        let end = c.boolean()?;
        let has_square = c.boolean()?;
        c.f32()?;
        if end {
            floats(c, 3)?;
        }
        if has_square {
            square(c)?;
        }
    }
    match kind {
        153 => floats(c, 3)?,
        154 => {
            floats(c, 3)?;
            c.i32()?;
        }
        155 | 158 => {
            c.i16()?;
        }
        156 | 157 => {
            character(c, kind == 156)?;
            floats(c, 4)?;
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Reads one hit envelope for `id` in `direction` from `c`.
///
/// # Errors
///
/// Rejects standalone strike subtypes and inconsistent attack structures.
fn attack(id: u16, direction: Direction, c: &mut Cursor<'_>) -> Result<(), Error> {
    match id {
        152 => {
            player(c, direction)?;
            let weapon = c.i32()?;
            let n = c.u8()?;
            if n > 127 {
                return Err(Error::Length);
            }
            for _ in 0..n {
                strike(c, weapon)?;
            }
        }
        159 => {
            character(c, true)?;
            character(c, false)?;
            c.i16()?;
            c.f32()?;
            c.utf()?;
            c.i8()?;
        }
        160 | 161 => {
            c.i16()?;
            if id == 160 {
                character(c, false)?;
            } else {
                c.i16()?;
            }
            c.boolean()?;
            c.f32()?;
        }
        162 | 163 => {
            let n = if id == 162 {
                1
            } else {
                usize::try_from(c.i16()?).map_err(|_| Error::Length)?
            };
            if n > c.remaining() / 18 {
                return Err(Error::Length);
            }
            for _ in 0..n {
                c.i16()?;
                floats(c, 3)?;
                c.i32()?;
            }
        }
        164..=166 => {
            character(c, false)?;
            c.i16()?;
            if id == 166 {
                c.i16()?;
            } else {
                character(c, id == 164)?;
            }
            damage(c)?;
            for _ in 0..3 {
                c.boolean()?;
            }
            if id != 166 {
                floats(c, 4)?;
            }
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Checks the outer region update in `c` and both nested chunk sizes.
///
/// # Errors
///
/// Rejects a mismatched size, unsupported save version or invalid floor count.
fn region_update(c: &mut Cursor<'_>) -> Result<(), Error> {
    c.i64()?;
    let size = c.remaining();
    if count(c.i32()?, size)? != size {
        return Err(Error::Length);
    }
    for _ in 0..count(c.i32()?, size / 28)? {
        // Both sizes include the four bytes used to store the size itself.
        let available = c.remaining();
        let record = count(c.i32()?, available)?;
        if c.i32()? != 253 {
            return Err(Error::Unsupported);
        }
        c.i32()?;
        c.i32()?;
        let available = c.remaining();
        let data = count(c.i32()?, available)?;
        let levels = count(c.i32()?, 31)? + 1;
        let length = count(c.i32()?, c.remaining())?;
        if record != 16 + data || data != 12 + length || length != 64 * levels {
            return Err(Error::Length);
        }
        c.bytes(length)?;
    }
    Ok(())
}

/// Reads the chunk and all individually framed state records in `c`.
///
/// # Errors
///
/// Rejects invalid indices, empty records, missing terminators and truncated states.
fn chunk(c: &mut Cursor<'_>) -> Result<(), Error> {
    c.i16()?;
    c.i16()?;
    let mut any = false;
    loop {
        let packed = c.i16()?;
        if packed == -1 && any {
            return Ok(());
        }
        if !(0..2048).contains(&packed) || c.i16()? < 0 {
            return Err(Error::Field);
        }
        c.i32()?;
        let len = usize::try_from(c.i16()?).map_err(|_| Error::Length)?;
        if len == 0 {
            return Err(Error::Length);
        }
        c.bytes(len)?;
        any = true;
    }
}

/// Reads a base object change in `c` without evaluating an object-specific operation.
///
/// # Errors
///
/// Rejects unknown target forms, unsupported changes and malformed arguments.
fn change(c: &mut Cursor<'_>) -> Result<(), Error> {
    match c.u8()? {
        1 | 2 => {
            c.i16()?;
        }
        0 | 3 | 4 => {
            floats(c, 3)?;
            c.i32()?;
        }
        _ => return Err(Error::Field),
    }
    match c.u8()? {
        4 => {
            c.f32()?;
        }
        5 => {
            c.utf()?;
        }
        7 => {
            c.boolean()?;
        }
        9 => {
            if c.i32()? != 0 {
                c.utf()?;
            }
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Consumes the source-derived payload for `id` sent in `direction` from `c`.
///
/// # Errors
///
/// Rejects unrelated ordinals, unsupported branches and invalid or truncated fields.
/// The shared reader checks trailing bytes after the selected layout returns.
pub(super) fn layout(id: u16, direction: Direction, c: &mut Cursor<'_>) -> Result<(), Error> {
    match id {
        152..=166 => attack(id, direction, c)?,
        173 => {
            player(c, direction)?;
            c.i32()?;
            c.i32()?;
            c.i16()?;
        }
        174 | 175 => player(c, direction)?,
        176 => floats(c, 3)?,
        178 | 179 => {
            if id == 179 {
                let stop = c.boolean()?;
                c.i16()?;
                if stop {
                    c.boolean()?;
                    return Ok(());
                }
            }
            c.utf()?;
            floats(c, 2)?;
            c.i8()?;
            if id == 178 {
                c.i16()?;
            }
            floats(c, 2)?;
        }
        181 | 185 => {
            c.utf()?;
            for _ in 0..3 {
                c.i32()?;
            }
            if id == 181 {
                c.f32()?;
            }
        }
        182 => {
            c.i16()?;
            c.u8()?;
        }
        186 => {
            if direction == Direction::Server {
                for _ in 0..3 {
                    table(c, 0)?;
                }
            }
        }
        188 => {
            c.u8()?;
            c.u8()?;
            c.boolean()?;
            floats(c, 5)?;
            c.utf()?;
            for _ in 0..3 {
                c.i32()?;
            }
            c.u8()?;
            c.u8()?;
            c.f32()?;
        }
        189 => {
            c.i32()?;
            c.i32()?;
            c.f32()?;
        }
        190 => {}
        193 => region_update(c)?,
        196 => {
            object(c, false)?;
            c.i32()?;
            c.boolean()?;
            c.i32()?;
        }
        197 => {
            let root @ [x, y, z] = [c.i32()?, c.i32()?, c.i32()?];
            let index = c.i8()?;
            if !(0..65536).contains(&x)
                || !(0..65536).contains(&y)
                || !(-32..=31).contains(&z)
                || index < 0
            {
                return Err(Error::Field);
            }
            let present = c.boolean()?;
            let state = c.u8()?;
            let class = c.u8()?;
            if class == 16 {
                if !present || state > 1 {
                    return Err(Error::Field);
                }
                c.i32()?;
                c.f32()?;
            } else if class == 17 {
                if !present || state != 0 {
                    return Err(Error::Field);
                }
                // Open, locked, key-locked and two distinct failed toggle attempts.
                for _ in 0..5 {
                    c.boolean()?;
                }
                if c.i32()? < 0 || !(-1..1024).contains(&c.i16()?) {
                    return Err(Error::Field);
                }
                if c.boolean()? {
                    garage(c, root, index)?;
                }
            }
        }
        198 => {
            if direction == Direction::Client && !(-1..=3).contains(&c.i8()?) {
                return Err(Error::Field);
            }
            c.utf()?;
            c.utf()?;
            if c.boolean()? {
                table(c, 0)?;
            }
        }
        199 => {
            moving(c)?;
            if c.boolean()? {
                table(c, 0)?;
            }
        }
        200 => change(c)?,
        202 => {
            if c.u8()? > 3 {
                return Err(Error::Field);
            }
            c.i32()?;
            c.i32()?;
            c.utf()?;
            human(c)?;
            let n = usize::try_from(c.i16()?).map_err(|_| Error::Length)?;
            if n > c.remaining() / 13 {
                return Err(Error::Length);
            }
            for _ in 0..n {
                item_visual(c)?;
            }
        }
        203 => {
            floats(c, 3)?;
            c.i32()?;
            c.boolean()?;
            c.i32()?;
            c.boolean()?;
            c.i32()?;
            c.i32()?;
        }
        204 => match c.u8()? {
            0 => floats(c, 3)?,
            1 => player(c, direction)?,
            2 => character(c, true)?,
            _ => return Err(Error::Field),
        },
        206 => {
            for _ in 0..4 {
                c.i32()?;
            }
            floats(c, 4)?;
        }
        207 => {
            for _ in 0..3 {
                c.i32()?;
            }
            c.f32()?;
        }
        212 | 219 => {
            c.i32()?;
            c.i32()?;
        }
        213 => {
            player(c, direction)?;
            floats(c, 3)?;
        }
        215 => chunk(c)?,
        217 => {
            c.i32()?;
            c.i32()?;
            floats(c, 2)?;
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}
