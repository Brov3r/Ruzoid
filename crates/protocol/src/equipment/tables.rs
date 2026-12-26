//! Typed action arguments and ordinary Kahlua item tables, never evaluated.

use super::*;

/// Consumes a finite f64 from `r`.
///
/// # Errors
///
/// Rejects a short or nonfinite value.
fn real(r: &mut Reader<'_>) -> Result<(), Error> {
    check(f64::from_be_bytes(take(&mut r.0)?).is_finite())
}

/// Consumes a table count from `r` with at most `limit` string keys.
///
/// # Errors
///
/// Rejects negative or excessive counts and missing key or value tags.
fn count(r: &mut Reader<'_>, limit: usize) -> Result<usize, Error> {
    let n = usize::try_from(r.int()?).map_err(|_| Error::Length)?;
    if n > limit || n > r.0.len() / 4 {
        return Err(Error::Length);
    }
    Ok(n)
}

/// Checks an ordinary Kahlua table in `r` at nesting level `depth`.
///
/// Level zero is the restricted string-only item mod-data form.
/// Action tables occupy levels one and two.
///
/// # Errors
///
/// Rejects unsupported tags, extra nesting, invalid strings or numbers,
/// excessive counts and truncated values.
fn ordinary(r: &mut Reader<'_>, depth: u8) -> Result<(), Error> {
    let n = count(r, if depth == 0 { 2 } else { 64 })?;
    if depth == 0 {
        check(n > 0)?;
    }
    for _ in 0..n {
        check(byte(r)? == 0 && !r.text()?.is_empty())?;
        match byte(r)? {
            0 => {
                r.text()?;
            }
            1 if depth > 0 => real(r)?,
            2 if depth == 1 => ordinary(r, 2)?,
            3 if depth > 0 => {
                flag(r)?;
            }
            _ => return Err(Error::Unsupported),
        }
    }
    Ok(())
}

/// Reads a PlayerID from `r`, including its separate signed local index.
///
/// # Errors
///
/// Rejects a missing or invalid online identity or a secondary local player.
fn player_id(r: &mut Reader<'_>) -> Result<(), Error> {
    check((0..1024).contains(&short(r)?) && matches!(byte(r)?, 0 | 255))
}

/// Checks the network table in `r` without resolving object references.
///
/// # Errors
///
/// Rejects unknown tags, invalid coordinates, excessive sizes and missing
/// entries or player references. No submitted actions run during parsing.
fn arguments(r: &mut Reader<'_>) -> Result<(), Error> {
    let mut player = false;
    for _ in 0..count(r, 8)? {
        check(byte(r)? == 1 && !r.text()?.is_empty())?;
        match byte(r)? {
            1 => {
                r.text()?;
            }
            2 => real(r)?,
            3 => ordinary(r, 1)?,
            5 => {
                flag(r)?;
            }
            6 => {
                check(container(r, Source::Client)? == Container::Inventory(Actor::Primary))?;
                item_id(r)?;
            }
            7 => {
                check(byte(r)? == 1)?;
                index(r)?;
                square(r)?;
            }
            8 => {
                player_id(r)?;
                player = true;
            }
            10 => {
                player_id(r)?;
                check((0..17).contains(&r.int()?))?;
            }
            13 => {
                square(r)?;
            }
            27 => {}
            _ => return Err(Error::Unsupported),
        }
    }
    check(player)
}

/// Reads a timed action from `r` for `source`.
///
/// # Errors
///
/// Rejects unsupported phases, an invalid identity, bad duration or
/// malformed request fields and arguments.
pub(super) fn timed<'a>(r: &mut Reader<'a>, source: Source) -> Result<Packet<'a>, Error> {
    let action = ActionId(byte(r)?);
    check(action.0 != 0)?;
    let state = byte(r)?;
    match (source, state, actor(r, source)?) {
        (Source::Client, 1, Actor::Primary) => {
            let kind = r.text()?;
            let name = r.text()?;
            check(!kind.trim().is_empty() && name.is_empty())?;
            let start = r.0;
            if kind == handcraft::KIND {
                handcraft::arguments(r, action)?;
            } else {
                arguments(r)?;
            }
            Ok(Packet::TimedRequest {
                action,
                kind,
                name,
                arguments: r.consumed(start)?,
            })
        }
        (Source::Server, 2 | 3, Actor::Online(player)) => {
            let duration = if state == 2 {
                Some(duration(r, true)?)
            } else {
                None
            };
            Ok(Packet::TimedResult {
                action,
                player,
                duration,
            })
        }
        _ => Err(Error::Unsupported),
    }
}

/// Validates the optional surface state in `r` for an item update.
///
/// # Errors
///
/// Rejects unsupported mask bits, excess patches, maps, truncated fields
/// and invalid staining levels.
fn surface(r: &mut Reader<'_>) -> Result<(), Error> {
    if flag(r)? {
        for _ in 0..18 {
            let mask = byte(r)?;
            check(mask & !63 == 0)?;
            for present in [16, 32] {
                if mask & present != 0 {
                    r.number(0.0, 1.0)?;
                }
            }
        }
    }
    check(byte(r)? == 0 && !flag(r)?)
}

/// Reads a non-sharpenable inventory item's field block from `r` for `source`.
///
/// The item definition determines whether a sharpness value exists. The
/// supported form omits it and has no custom item name. Fluid-bearing
/// records use the source-derived version-253 component subset.
///
/// # Errors
///
/// Rejects mismatched owners, truncated or malformed fields, excessive text
/// and unsupported optional features.
pub(super) fn fields<'a>(r: &mut Reader<'a>, source: Source) -> Result<Packet<'a>, Error> {
    let owner = actor(r, source)?;
    check(container(r, source)? == Container::Inventory(owner))?;
    let item = item_id(r)?;
    let start = r.0;
    for _ in 0..6 {
        r.int()?;
    }
    flag(r)?;
    for _ in 0..3 {
        r.number(0.0, 100.0)?;
    }
    flag(r)?;
    r.int()?;
    r.number(f32::MIN, f32::MAX)?;
    r.number(0.0, f32::MAX)?;
    r.number(0.0, f32::MAX)?;
    r.int()?;
    check(!flag(r)?)?;
    if flag(r)? {
        r.text()?;
    }
    r.int()?;
    r.text()?;
    r.text()?;
    let fluid = flag(r)?;
    if fluid {
        let (_, tail) =
            crate::fluids::FluidContainer::prefix(r.0).map_err(|error| match error {
                crate::fluids::Error::Length => Error::Length,
                crate::fluids::Error::Field => Error::Field,
                crate::fluids::Error::Unsupported => Error::Unsupported,
            })?;
        r.0 = tail;
    }
    let mod_data = flag(r)?;
    if mod_data {
        ordinary(r, 0)?;
    }
    flag(r)?;
    surface(r)?;
    // The shortest no-table variant has neither strings nor optional records.
    check(fluid || mod_data || r.consumed(start)?.len() == PLAIN_FIELDS)?;
    Ok(Packet::ItemFields {
        actor: owner,
        item,
        fields: r.consumed(start)?,
    })
}
