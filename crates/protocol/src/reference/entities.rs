//! Source-derived admission, character, simulation and vehicle layouts.
//!
//! The reference cursor collects typed fields. Every unimplemented optional
//! payload is rejected before the cursor can accept it as another section.

use super::{
    Cursor, Direction, Error,
    fields::{count, floats, groups, moving_object, player, require, square, table},
};

/// Reads the reference payload for `id` from `c` in the sender's `direction`.
///
/// The caller checks sender restrictions and complete consumption.
///
/// # Errors
///
/// Rejects unknown variants, invalid fields, excessive counts and truncated data.
pub(super) fn layout(id: u16, direction: Direction, c: &mut Cursor<'_>) -> Result<(), Error> {
    match id {
        0 => checksum(c, direction)?,
        10 => {
            c.utf()?;
            if direction == Direction::Client {
                c.utf()?;
                c.utf()?;
                c.utf()?;
                c.i32()?;
            }
        }
        11 => {
            c.utf()?;
            c.utf()?;
        }
        12 => {}
        14 | 20 | 26 | 29..=34 | 37 | 54 | 65 => player_fields(c, id, direction)?,
        22 | 53 | 64 => death(c, id)?,
        25 => {
            moving_object(c)?;
            c.utf()?;
            match direction {
                Direction::Client => match c.u8()? {
                    0 => require(c.i32()? == -1)?,
                    7 => {
                        player(c, direction)?;
                        require(c.i32()? != -1)?;
                    }
                    _ => return Err(Error::Unsupported),
                },
                Direction::Server => {
                    if c.boolean()? {
                        return Err(Error::Unsupported);
                    }
                }
            }
        }
        38 => {
            c.boolean()?;
            let n = count(c.i8()?, 127)?;
            for _ in 0..n {
                c.utf()?;
            }
        }
        40 => chunk(c)?,
        44 => {
            let n = count(c.i32()?, 4096)?;
            for _ in 0..n {
                c.i32()?;
            }
        }
        46..=49 => {
            if direction == Direction::Server {
                c.boolean()?;
            }
            let n = count(c.i16()?, 4096)?;
            for _ in 0..n {
                zombie(c)?;
            }
        }
        50 => {
            let n = count(c.i16()?, 4096)?;
            for _ in 0..n {
                c.i16()?;
            }
        }
        52 => {
            c.i16()?;
            floats(c, 4)?;
        }
        56 => {
            c.i16()?;
            require(c.u8()? <= 3)?;
            moving_object(c)?;
        }
        58 => animal_command(c)?,
        59 | 61 | 62 => {
            animal_ids(c)?;
            if id == 59 || direction == Direction::Client {
                animal_ids(c)?;
            } else {
                // A requested animal response includes a species-specific save.
                if c.i32()? != 0 {
                    return Err(Error::Unsupported);
                }
                let n = count(c.i32()?, 4096)?;
                for _ in 0..n {
                    c.i16()?;
                    animal(c)?;
                }
            }
        }
        60 => animal(c)?,
        63 => {
            require(c.u8()? <= 2)?;
            c.i16()?;
            c.i16()?;
            floats(c, 3)?;
            c.utf()?;
            c.boolean()?;
        }
        66 => {
            square(c)?;
            track(c)?;
        }
        67 => {
            if c.boolean()? {
                track(c)?;
            } else {
                c.i32()?;
                c.i32()?;
            }
        }
        69..=74 | 77..=86 => vehicle(c, id, direction)?,
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Reads the content comparison selected by the sender's `direction` from `c`.
///
/// # Errors
///
/// Rejects unsupported subtypes, inconsistent ranges, malformed text,
/// excessive file or digest lengths and incomplete input.
fn checksum(c: &mut Cursor<'_>, direction: Direction) -> Result<(), Error> {
    match (c.i16()?, direction) {
        (1, Direction::Client) => {
            for _ in 0..3 {
                c.utf()?;
            }
        }
        (1, Direction::Server) => {
            for _ in 0..3 {
                c.boolean()?;
            }
        }
        (2, Direction::Client) => {
            let first = c.i16()?;
            let last = c.i16()?;
            require(first >= 0 && last >= first && last - first < 10)?;
            for _ in first..=last {
                let length = count(c.i16()?, 64)?;
                c.bytes(length)?;
            }
        }
        (2, Direction::Server) => {
            require(c.i16()? >= 0)?;
            c.boolean()?;
        }
        (3, Direction::Client) => {
            require(c.i16()? >= 0)?;
            let n = count(c.i16()?, 20)?;
            require(n > 0)?;
            for _ in 0..n {
                c.utf()?;
                let length = count(c.i8()?, 64)?;
                c.bytes(length)?;
            }
        }
        (3, Direction::Server) => {
            require(c.i16()? >= 0)?;
            c.utf()?;
            require((1..=3).contains(&c.i8()?))?;
        }
        (4, _) => {
            c.utf()?;
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Validates the part boundaries of a compressed file in `c`.
///
/// # Errors
///
/// Rejects empty files, inconsistent lengths or offsets and short input.
fn chunk(c: &mut Cursor<'_>) -> Result<(), Error> {
    c.i32()?;
    let parts = i64::from(c.i32()?);
    let index = i64::from(c.i32()?);
    let total = i64::from(c.i32()?);
    let offset = i64::from(c.i32()?);
    let length = count(c.i32()?, 1000)?;
    require(
        total > 0
            && parts == (total + 999) / 1000
            && (0..parts).contains(&index)
            && offset == index * 1000,
    )?;
    require(i64::try_from(length).map_err(|_| Error::Length)? == (total - offset).min(1000))?;
    c.bytes(length)?;
    Ok(())
}

/// Reads the movement vector and any path waypoint from `c`.
///
/// # Errors
///
/// Rejects missing or non-finite fields.
fn prediction(c: &mut Cursor<'_>) -> Result<(), Error> {
    let path = c.u8()? == 2;
    floats(c, 6)?;
    c.i8()?;
    if path {
        floats(c, 2)?;
    }
    Ok(())
}

/// Reads player-led layouts from `c` using packet `id` and sender `direction`.
///
/// # Errors
///
/// Rejects invalid actors, counts, flags, variable tags or incomplete fields.
fn player_fields(c: &mut Cursor<'_>, id: u16, direction: Direction) -> Result<(), Error> {
    player(c, direction)?;
    match id {
        14 => {
            prediction(c)?;
            c.i16()?;
            let n = count(c.u8()?, 2)?;
            for _ in 0..n {
                require(c.u8()? < 14)?;
                c.f32()?;
            }
            c.boolean()?;
            c.i16()?;
        }
        20 => {
            c.i8()?;
            c.f32()?;
            c.i32()?;
            c.i32()?;
        }
        26 => {
            c.utf()?;
            match c.u8()? {
                0 => {
                    c.utf()?;
                }
                1 => {
                    c.boolean()?;
                }
                2 => {
                    c.f32()?;
                }
                _ => return Err(Error::Field),
            }
        }
        29 => {
            c.utf()?;
            c.f32()?;
        }
        30 | 32 => {
            c.utf()?;
        }
        31 => {
            c.utf()?;
            table(c, 0)?;
        }
        33 => {
            square(c)?;
            match c.u8()? {
                1..=3 => {}
                5 => {
                    square(c)?;
                }
                _ => return Err(Error::Unsupported),
            }
        }
        34 => {
            for _ in 0..c.u8()? {
                c.i32()?;
                c.f32()?;
            }
        }
        37 => player(c, Direction::Server)?,
        54 => floats(c, 2)?,
        65 => {
            if direction == Direction::Server {
                track(c)?;
            }
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Reads an announcement for victim packet `id` from `c`.
///
/// # Errors
///
/// Rejects mismatched entity types, unsupported items, invalid equipment
/// indices and malformed or incomplete fields.
fn death(c: &mut Cursor<'_>, id: u16) -> Result<(), Error> {
    floats(c, 3)?;
    c.i16()?;
    require(c.u8()? == 4)?;
    c.i16()?;
    let victim = match id {
        22 => 1,
        53 => 2,
        64 => 3,
        _ => return Err(Error::Unsupported),
    };
    require(c.u8()? == victim)?;
    c.i16()?;
    require(c.u8()? <= 3)?;
    c.f32()?;
    c.boolean()?;
    c.f32()?;
    c.i16()?;
    if id != 64 {
        c.utf()?;
        c.boolean()?;
        let instances = groups(c)?;
        c.boolean()?;
        c.i32()?;
        for _ in 0..2 {
            let entries = count(c.u8()?, 127)?;
            for _ in 0..entries {
                require(!c.utf()?.is_empty())?;
                require(usize::try_from(c.i16()?).is_ok_and(|index| index < instances))?;
            }
        }
    }
    Ok(())
}

/// Reads one variable-size zombie report from `c`.
///
/// # Errors
///
/// Rejects undefined walk or state ordinals, unsupported goals, incorrect
/// corpse tags, incomplete sections and non-finite movement data.
fn zombie(c: &mut Cursor<'_>) -> Result<(), Error> {
    c.i16()?;
    let flags = c.u8()?;
    floats(c, 2)?;
    c.i32()?;
    c.i16()?;
    require(c.u8()? < 13)?;
    if flags & 8 != 0 {
        c.i16()?;
    }
    if flags & 64 != 0 {
        c.i8()?;
    }
    if flags & 2 != 0 {
        for _ in 0..3 {
            c.i16()?;
        }
    }
    c.f32()?;
    if flags & 4 != 0 {
        c.i16()?;
        c.u8()?;
        floats(c, 2)?;
        c.i8()?;
    }
    if flags & 1 != 0 {
        require(c.u8()? < 41)?;
    }
    if flags & 32 != 0 {
        c.i16()?;
        require(c.u8()? == 4)?;
    }
    if flags & 16 != 0 {
        match c.u8()? {
            0 => {}
            1 => player(c, Direction::Server)?,
            2 | 3 => floats(c, 3)?,
            _ => return Err(Error::Unsupported),
        }
    }
    if flags & 128 != 0 {
        c.i16()?;
        c.utf()?;
    }
    c.i32()?;
    Ok(())
}

/// Reads one count-prefixed deletion, ownership or request list from `c`.
///
/// # Errors
///
/// Rejects more than 4096 entries, negative counts and incomplete IDs.
fn animal_ids(c: &mut Cursor<'_>) -> Result<(), Error> {
    let n = count(c.i32()?, 4096)?;
    for _ in 0..n {
        c.i16()?;
    }
    Ok(())
}

/// Reads one animal operation or a bounded genome update from `c`.
///
/// # Errors
///
/// Rejects item-bearing commands, unknown references, excessive gene
/// counts, incomplete structures and invalid values.
fn animal_command(c: &mut Cursor<'_>) -> Result<(), Error> {
    let command = c.u8()?;
    require(command <= 15)?;
    c.u8()?;
    c.i16()?;
    if command == 14 {
        let n = count(c.i32()?, 1024)?;
        for _ in 0..n {
            c.i32()?;
            c.utf()?;
            for _ in 0..2 {
                c.utf()?;
                floats(c, 2)?;
                require(c.u8()? <= 3)?;
                c.utf()?;
            }
        }
    } else {
        c.i16()?;
        c.i16()?;
        match c.u8()? {
            0 => {}
            1 => {
                c.i16()?;
                square(c)?;
            }
            _ => return Err(Error::Field),
        }
        c.i16()?;
        require(c.u8()? == 4)?;
        for _ in 0..3 {
            c.i32()?;
        }
        if c.i32()? != -1 {
            return Err(Error::Unsupported);
        }
    }
    Ok(())
}

/// Reads one standalone or embedded animal state from `c`.
///
/// # Errors
///
/// Rejects unknown state, location or mask values, incomplete fields,
/// invalid UTF and non-finite quantities.
fn animal(c: &mut Cursor<'_>) -> Result<(), Error> {
    let flags = c.u16()?;
    require(flags & !0x1fff == 0)?;
    c.u8()?;
    require(c.u8()? < 41)?;
    let location = c.u8()?;
    match location {
        0 | 3 | 4 => {}
        1 => {
            c.i8()?;
            c.i8()?;
        }
        2 => {
            c.i16()?;
        }
        _ => return Err(Error::Field),
    }
    prediction(c)?;
    if flags & 2 != 0 {
        c.utf()?;
    }
    if flags & 4 != 0 {
        c.utf()?;
        c.utf()?;
    }
    if flags & 6 != 0 {
        square(c)?;
    }
    if location == 4 {
        return Ok(());
    }
    if flags & 32 != 0 {
        c.f32()?;
        c.i64()?;
    }
    if flags & 64 != 0 {
        c.f32()?;
    }
    if flags & 128 != 0 {
        c.i8()?;
    }
    if flags & 16 != 0 {
        c.i32()?;
    }
    if flags & 256 != 0 {
        c.utf()?;
    }
    if flags & 512 != 0 {
        c.i16()?;
    }
    if flags & 1024 != 0 {
        c.f32()?;
    }
    if flags & 2048 != 0 {
        c.i32()?;
    }
    if flags & 4096 != 0 {
        c.i8()?;
    }
    c.i32()?;
    c.f32()?;
    for _ in 0..4 {
        c.i8()?;
    }
    Ok(())
}

/// Reads the common track fields from `c`, including optional direction.
///
/// # Errors
///
/// Rejects missing or malformed names, flags and coordinates.
fn track(c: &mut Cursor<'_>) -> Result<(), Error> {
    c.utf()?;
    c.utf()?;
    c.i32()?;
    c.i32()?;
    if c.boolean()? {
        c.i32()?;
    }
    c.i64()?;
    c.boolean()?;
    Ok(())
}

/// Reads a vehicle layout selected by `id` and sender `direction` from `c`.
///
/// # Errors
///
/// Rejects invalid seat or player references, unsupported vehicle variants
/// and truncated or malformed fields.
fn vehicle(c: &mut Cursor<'_>, id: u16, direction: Direction) -> Result<(), Error> {
    // The passenger's local slot replaces the vehicle ID only on request.
    let vehicle_id = if id == 79 {
        require((0..4).contains(&c.i32()?))?;
        None
    } else {
        Some(c.i16()?)
    };
    match id {
        69 => {
            floats(c, 3)?;
            vehicle_save(c, vehicle_id.ok_or(Error::Field)?)?;
            authorization(c)?;
            interpolation(c)?;
        }
        70 => {
            floats(c, 3)?;
            vehicle_delta(c)?;
        }
        71 | 72 => {
            c.i64()?;
            floats(c, 13)?;
            require(c.u8()? <= 9)?;
            wheels(c)?;
            c.f32()?;
        }
        73 | 74 => {
            c.i16()?;
            if id == 73 {
                c.utf()?;
                c.utf()?;
            }
        }
        77 => {
            player(c, Direction::Server)?;
            c.boolean()?;
        }
        78 => {
            require(c.i32()? >= 0)?;
            c.utf()?;
        }
        79 | 80 => {
            if id == 80 {
                require(c.i32()? >= 0)?;
            }
            c.i32()?;
            c.i32()?;
            c.i64()?;
        }
        81..=83 => {
            player(c, direction)?;
            require(c.i32()? >= 0)?;
            if id == 83 {
                require(c.i32()? >= 0)?;
            }
        }
        84 | 86 => {
            let mask = if id == 84 { 0x1fff } else { c.u16()? };
            vehicle_audio(c, mask)?;
        }
        85 => {}
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Reads a vehicle's simulation authority and online player from `c`.
///
/// # Errors
///
/// Rejects unknown authorization ordinals or short input.
fn authorization(c: &mut Cursor<'_>) -> Result<(), Error> {
    require((0..=4).contains(&c.i32()?))?;
    c.i16()?;
    Ok(())
}

/// Reads up to four groups of wheel physics values from `c`.
///
/// # Errors
///
/// Rejects invalid wheel counts, non-finite values or short input.
fn wheels(c: &mut Cursor<'_>) -> Result<(), Error> {
    let n = count(c.i16()?, 4)?;
    floats(c, 4 * n)
}

/// Checks a nested block in `c` starting with a signed byte length.
///
/// `parse` consumes the fields and excludes the final 255 marker from
/// the declared size.
///
/// # Errors
///
/// Propagates malformed fields and rejects an incorrect size or marker.
fn sized(
    c: &mut Cursor<'_>,
    parse: impl FnOnce(&mut Cursor<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    let len = count(c.i16()?, c.remaining())?;
    let before = c.remaining();
    parse(c)?;
    require(before - c.remaining() == len && c.u8()? == 255)
}

/// Reads a framed interpolation sample from `c`.
///
/// # Errors
///
/// Rejects inconsistent frame lengths, short input or invalid physics fields.
fn interpolation(c: &mut Cursor<'_>) -> Result<(), Error> {
    sized(c, |c| {
        c.i64()?;
        floats(c, 12)?;
        wheels(c)
    })
}

/// Reads the state blocks selected by the update mask in `c`.
///
/// # Errors
///
/// Rejects unsupported component masks, incorrect framing or malformed
/// engine, light, part and authorization values.
fn vehicle_delta(c: &mut Cursor<'_>) -> Result<(), Error> {
    let flags = c.u16()?;
    if flags & !(2 | 4 | 8 | 1024 | 2048 | 32 | 64 | 8192) != 0 {
        return Err(Error::Unsupported);
    }
    sized(c, |c| {
        if flags & 2 != 0 {
            interpolation(c)?;
        }
        if flags & 4 != 0 {
            let state = c.u8()?;
            require(state <= 7)?;
            for _ in 0..3 {
                c.i32()?;
            }
            if matches!(state, 4 | 7) {
                c.u8()?;
            }
        }
        if flags & 8 != 0 {
            c.boolean()?;
            c.boolean()?;
            for _ in 0..c.u8()? {
                c.boolean()?;
            }
        }
        if flags & 1024 != 0 {
            let sounds = c.u8()?;
            require(sounds < 16)?;
            if sounds & 2 != 0 {
                c.f64()?;
            }
            c.u8()?;
            c.u8()?;
        }
        for kind in [2048, 32] {
            if flags & kind == 0 {
                continue;
            }
            let n = c.u8()?;
            sized(c, |c| {
                for _ in 0..n {
                    c.u8()?;
                    if kind == 2048 {
                        c.i32()?;
                    } else {
                        c.f32()?;
                    }
                }
                Ok(())
            })?;
        }
        if flags & 64 != 0 {
            for _ in 0..c.u8()? {
                c.u8()?;
                c.u8()?;
            }
        }
        if flags & 8192 != 0 {
            authorization(c)?;
        }
        Ok(())
    })
}

/// Reads a limited version-253 vehicle save from `c` for `vehicle_id`.
///
/// The caller reads authority and interpolation. The supported variant
/// has no passenger slots, animals, installed item records or keys.
///
/// # Errors
///
/// Rejects unsupported nested state, mismatched IDs, invalid flags,
/// non-finite values and missing fields.
fn vehicle_save(c: &mut Cursor<'_>, vehicle_id: i16) -> Result<(), Error> {
    require(c.boolean()? && c.u8()? == 33)?;
    floats(c, 5)?;
    c.i32()?;
    if c.boolean()? {
        table(c, 0)?;
    }
    floats(c, 5)?;
    c.utf()?;
    c.i32()?;
    c.boolean()?;
    for _ in 0..7 {
        c.i32()?;
    }
    c.i8()?;
    for _ in 0..4 {
        c.boolean()?;
    }
    c.i8()?;
    c.i8()?;
    let parts = count(c.i16()?, 256)?;
    for _ in 0..parts {
        c.utf()?;
        c.boolean()?;
        c.f32()?;
        // Installed item, container, mod data, radio and light are unsupported.
        for _ in 0..5 {
            if c.boolean()? {
                return Err(Error::Unsupported);
            }
        }
        if c.boolean()? {
            for _ in 0..3 {
                c.boolean()?;
            }
        }
        if c.boolean()? {
            c.u8()?;
            c.boolean()?;
        }
        c.i32()?;
        c.f32()?;
        c.i32()?;
        floats(c, 2)?;
        if c.boolean()? {
            return Err(Error::Unsupported);
        }
    }
    for _ in 0..4 {
        c.boolean()?;
    }
    floats(c, 4)?;
    c.i32()?;
    require(c.i16()? == vehicle_id)?;
    c.i32()?;
    c.boolean()?;
    c.f64()?;
    c.utf()?;
    c.f64()?;
    if c.boolean()? {
        return Err(Error::Unsupported);
    }
    let n = count(c.i8()?, 127)?;
    for _ in 0..n {
        c.utf()?;
        c.i8()?;
    }
    if c.boolean()? {
        c.i32()?;
        c.utf()?;
        c.utf()?;
        c.f32()?;
    }
    c.i32()?;
    c.f32()?;
    for _ in 0..3 {
        c.boolean()?;
    }
    if c.i32()? != 1 || c.boolean()? {
        return Err(Error::Unsupported);
    }
    Ok(())
}

/// Reads audio groups selected by `mask` from `c` in increasing bit order.
///
/// # Errors
///
/// Rejects unknown groups, engine or road ordinals and malformed data.
fn vehicle_audio(c: &mut Cursor<'_>, mask: u16) -> Result<(), Error> {
    require(mask <= 0x1fff)?;
    if mask & 1 != 0 {
        c.utf()?;
    }
    if mask & 2 != 0 {
        floats(c, 3)?;
    }
    if mask & 4 != 0 {
        require(c.u8()? < 8)?;
    }
    if mask & 8 != 0 {
        c.u16()?;
    }
    if mask & 16 != 0 {
        c.i16()?;
    }
    if mask & 32 != 0 {
        c.i8()?;
    }
    if mask & 64 != 0 {
        c.i8()?;
    }
    if mask & 128 != 0 {
        c.i8()?;
        c.i8()?;
    }
    if mask & 256 != 0 {
        c.utf()?;
    }
    for bit in [512, 1024, 2048] {
        if mask & bit != 0 {
            c.i8()?;
        }
    }
    if mask & 4096 != 0 {
        require(c.u8()? < 10)?;
    }
    Ok(())
}
