//! Direction-aware decoding with bounded reads for every dynamic field.

use super::*;
use crate::login::take;

#[path = "tables.rs"]
mod tables;

/// Checks a supported wire field `condition`.
///
/// # Errors
///
/// Returns a generic field error on failure, without retaining private data.
fn check(condition: bool) -> Result<(), Error> {
    if condition { Ok(()) } else { Err(Error::Field) }
}

/// Consumes the next unsigned byte from `r`.
///
/// # Errors
///
/// Rejects a missing byte.
fn byte(r: &mut Reader<'_>) -> Result<u8, Error> {
    Ok(u8::from_be_bytes(take(&mut r.0)?))
}

/// Consumes a canonical boolean from `r`.
///
/// # Errors
///
/// Rejects a missing value or any byte other than zero or one.
fn flag(r: &mut Reader<'_>) -> Result<bool, Error> {
    match byte(r)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(Error::Field),
    }
}

/// Consumes a signed big-endian short from `r`.
///
/// # Errors
///
/// Rejects a truncated short.
fn short(r: &mut Reader<'_>) -> Result<i16, Error> {
    Ok(i16::from_be_bytes(take(&mut r.0)?))
}

/// Consumes a nonnegative index from `r`.
///
/// # Errors
///
/// Rejects a missing or negative short.
fn index(r: &mut Reader<'_>) -> Result<i16, Error> {
    let n = short(r)?;
    check(n >= 0)?;
    Ok(n)
}

/// Consumes a signed duration from `r`, with optional `sentinel` support.
///
/// # Errors
///
/// Rejects truncation or a negative duration other than an allowed minus one.
fn duration(r: &mut Reader<'_>, sentinel: bool) -> Result<i64, Error> {
    let n = i64::from_be_bytes(take(&mut r.0)?);
    check(n >= 0 || (sentinel && n == -1))?;
    Ok(n)
}

/// Reads an instance ID from `r`.
///
/// # Errors
///
/// Rejects the empty hand marker and incomplete fields.
fn item_id(r: &mut Reader<'_>) -> Result<ItemId, Error> {
    let id = r.int()?;
    check(id != -1)?;
    Ok(ItemId(id))
}

/// Consumes the character reference sent by `source` from `r`.
///
/// # Errors
///
/// Rejects non-primary slots, invalid OnlineIDs and missing fields.
fn actor(r: &mut Reader<'_>, source: Source) -> Result<Actor, Error> {
    match (source, short(r)?) {
        (Source::Client, 0) => Ok(Actor::Primary),
        (Source::Server, id @ 0..=1023) => Ok(Actor::Online(OnlineId(id))),
        _ => Err(Error::Field),
    }
}

/// Reads a square from `r` with horizontal tile indices and a signed floor.
///
/// # Errors
///
/// Rejects truncated coordinates and positions outside the supported world.
fn square(r: &mut Reader<'_>) -> Result<[i32; 3], Error> {
    let x = r.int()?;
    let y = r.int()?;
    let z = i32::from(i8::from_be_bytes(take(&mut r.0)?));
    check((0..65536).contains(&x) && (0..65536).contains(&y) && (-32..=31).contains(&z))?;
    Ok([x, y, z])
}

/// Reads a ContainerID from `r`, resolving references according to `source`.
///
/// # Errors
///
/// Rejects truncated, unobserved, multi-square or out-of-range references.
fn container(r: &mut Reader<'_>, source: Source) -> Result<Container, Error> {
    Ok(match byte(r)? {
        1 => Container::Body {
            square: square(r)?,
            index: index(r)?,
        },
        4 => Container::Object {
            square: square(r)?,
            object: index(r)?,
            index: index(r)?,
        },
        7 => Container::Inventory(actor(r, source)?),
        9 => {
            let tile = square(r)?;
            check(byte(r)? == 0)?;
            Container::Floor(tile)
        }
        _ => return Err(Error::Unsupported),
    })
}

/// Reads a version-253 item from `r`, borrowing its definition-specific suffix.
///
/// # Errors
///
/// Rejects missing or oversized items and invalid dictionary or instance fields.
fn item<'a>(r: &mut Reader<'a>) -> Result<Item<'a>, Error> {
    let size = usize::try_from(r.int()?).map_err(|_| Error::Length)?;
    if !(8..=4096).contains(&size) {
        return Err(Error::Length);
    }
    let mut entry = Reader(r.bytes(size)?);
    let registry = index(&mut entry)?;
    check(byte(&mut entry)? == 255)?;
    let id = item_id(&mut entry)?;
    Ok(Item {
        registry,
        id,
        fields: entry.0,
    })
}

/// Decodes hand selection or a server notification from `r` for `source`.
///
/// # Errors
///
/// Rejects an invalid actor, unsupported hand combinations and malformed items.
fn equip<'a>(r: &mut Reader<'a>, source: Source) -> Result<Packet<'a>, Error> {
    let id = short(r)?;
    match source {
        Source::Client => {
            let requested = r.int()?;
            check(r.int()? == -1 && (id == 0 || (id == -1 && requested == -1)))?;
            Ok(Packet::EquipRequest {
                assigned: id == 0,
                primary: (requested != -1).then_some(ItemId(requested)),
            })
        }
        Source::Server => {
            check((0..1024).contains(&id))?;
            let primary = if flag(r)? {
                let item = item(r)?;
                check(!flag(r)?)?;
                Some(item)
            } else {
                None
            };
            check(byte(r)? == 0)?;
            Ok(Packet::Equip {
                player: OnlineId(id),
                primary,
            })
        }
    }
}

/// Reads the bounded clothing list in `r`, borrowing item and location strings.
///
/// # Errors
///
/// Rejects duplicates, invalid colors, names or textures, extra patches and
/// missing or excessive entries.
fn garments<'a>(r: &mut Reader<'a>) -> Result<Vec<Garment<'a>>, Error> {
    let n = usize::from(byte(r)?);
    if !(1..=LIST_LIMIT).contains(&n) || n > r.0.len() / 33 {
        return Err(Error::Length);
    }
    let mut items = Vec::with_capacity(n);
    for _ in 0..n {
        let id = item_id(r)?;
        let kind = r.text()?;
        let location = r.text()?;
        let texture = r.int()?;
        let base = r.int()?;
        check(
            !kind.trim().is_empty()
                && !location.trim().is_empty()
                && (-1..=127).contains(&texture)
                && (-1..=127).contains(&base),
        )?;
        check(!items.iter().any(|g: &Garment<'_>| g.id == id))?;
        let mut tint = [0.0; 4];
        for value in &mut tint {
            *value = r.number(0.0, 1.0)?;
        }
        check(byte(r)? == 0)?;
        items.push(Garment {
            id,
            kind,
            location,
            texture,
            base,
            tint,
        });
    }
    Ok(items)
}

/// Reads surface details for `owner` from `r` and borrows the validated layers.
///
/// # Errors
///
/// Rejects invalid masks, fractions or condition, missing clothing, patches,
/// unsupported lengths and malformed optional weapon fields.
fn visuals<'a>(r: &mut Reader<'a>, owner: Actor) -> Result<Packet<'a>, Error> {
    let n = usize::from(byte(r)?);
    if !(1..=LIST_LIMIT).contains(&n) {
        return Err(Error::Length);
    }
    let layers = r.bytes(n * 230)?.as_chunks::<230>().0;
    for layer in layers {
        let mut data = Reader(layer);
        for _ in 0..18 {
            for _ in 0..4 {
                flag(&mut data)?;
            }
            data.number(0.0, 1.0)?;
            data.number(0.0, 1.0)?;
        }
        check(byte(&mut data)? == 0 && flag(&mut data)?)?;
        data.number(0.0, 100.0)?;
        data.number(0.0, 100.0)?;
        check(data.int()? >= 0)?;
    }
    let weapon = if flag(r)? {
        Some((item_id(r)?, r.number(0.0, 100.0)?))
    } else {
        None
    };
    Ok(Packet::Visuals {
        actor: owner,
        layers,
        weapon,
    })
}

/// Reads a single-item transfer from `r` in the direction selected by `source`.
///
/// # Errors
///
/// Rejects other states, counts or flags and mismatched inventory owners.
fn transfer<'a>(r: &mut Reader<'a>, source: Source) -> Result<Packet<'a>, Error> {
    let action = ActionId(byte(r)?);
    let state = byte(r)?;
    let owner = actor(r, source)?;
    check(r.int()? == 1)?;
    let item = item_id(r)?;
    let from = container(r, source)?;
    let to = container(r, source)?;
    match (from, to) {
        (Container::Inventory(id), Container::Object { .. } | Container::Floor(_))
        | (Container::Object { .. }, Container::Inventory(id))
            if id == owner => {}
        _ => return Err(Error::Unsupported),
    }
    let phase = match (source, state, byte(r)?) {
        (Source::Client, 1, 0) => Phase::Request,
        (Source::Server, 2, 4) => Phase::Accepted(duration(r, false)?),
        (Source::Server, 3, 4) => Phase::Done(duration(r, false)?),
        _ => return Err(Error::Unsupported),
    };
    Ok(Packet::Transfer {
        action,
        phase,
        actor: owner,
        item,
        from,
        to,
    })
}

/// Reads server additions from `r`, retaining item payloads by reference.
///
/// # Errors
///
/// Rejects unsupported containers, missing groups, excessive counts,
/// malformed items and repeated identities.
fn additions<'a>(r: &mut Reader<'a>) -> Result<Packet<'a>, Error> {
    let target = container(r, Source::Server)?;
    if matches!(target, Container::Floor(_)) {
        return Err(Error::Unsupported);
    }
    let count = r.count(LIST_LIMIT)?;
    if count == 0 || count > r.0.len() / 16 {
        return Err(Error::Length);
    }
    let mut groups = Vec::with_capacity(count);
    for _ in 0..count {
        let instances = r.int()?;
        check(matches!(instances, 1 | 2))?;
        let item = item(r)?;
        let second = if instances == 2 {
            Some(item_id(r)?)
        } else {
            None
        };
        check(second != Some(item.id))?;
        for id in [Some(item.id), second].into_iter().flatten() {
            check(
                !groups
                    .iter()
                    .any(|group: &Group<'_>| group.item.id == id || group.second == Some(id)),
            )?;
        }
        groups.push(Group { item, second });
    }
    Ok(Packet::Add { target, groups })
}

/// Checks the verified ordered argument list for one timed action.
impl Unequip {
    /// Decodes a complete client `body` for the authenticated `player`.
    ///
    /// The envelope and inventory both identify local slot zero. The nested
    /// character also has to match the server-assigned OnlineID. The returned
    /// instance still requires an authoritative equipment lookup.
    ///
    /// # Errors
    ///
    /// Rejects truncated or extra data, another action or sender, an empty
    /// item reference, any change in argument order, tags or field names,
    /// and variants outside the observed initial time and null reason.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{ActionId, ItemId, Unequip}};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/equipment/unequip.bin"));
    /// let request = Unequip::decode(body, OnlineId(4))?;
    /// assert_eq!(request.action, ActionId(8));
    /// assert_eq!(request.item, ItemId(700));
    /// # Ok::<(), protocol::equipment::Error>(())
    /// ```
    pub fn decode(body: &[u8], player: OnlineId) -> Result<Self, Error> {
        if body.len() != 94 {
            return Err(Error::Length);
        }
        let [0x86, 0, 122, id, 1, 0, 0, args @ ..] = body else {
            return Err(Error::Message);
        };
        check(*id != 0 && (0..1024).contains(&player.0))?;
        let mut r = Reader(args);
        check(r.text()? == "ISUnequipAction" && r.text()?.is_empty() && r.int()? == 4)?;
        argument(&mut r, "character", 8)?;
        check(short(&mut r)? == player.0 && byte(&mut r)? == 0)?;
        argument(&mut r, "item", 6)?;
        check(container(&mut r, Source::Client)? == Container::Inventory(Actor::Primary))?;
        let item = item_id(&mut r)?;
        argument(&mut r, "maxTimeInit", 2)?;
        check(take(&mut r.0)? == 50.0_f64.to_be_bytes())?;
        argument(&mut r, "reason", 27)?;
        check(r.0.is_empty())?;
        Ok(Self {
            action: ActionId(*id),
            item,
        })
    }
}

/// Consumes one expected string `key` and value `tag` from the action reader `r`.
///
/// # Errors
///
/// Rejects missing or unexpected fields before reading their values.
fn argument(r: &mut Reader<'_>, key: &str, tag: u8) -> Result<(), Error> {
    check(byte(r)? == 1 && r.text()? == key && byte(r)? == tag)
}

/// Validates complete messages, including each direction's identity convention.
impl<'a> Packet<'a> {
    /// Decodes one reassembled game `body` from `source`.
    ///
    /// The returned packet borrows variable fields for as long as `body`
    /// remains available. The caller must know that ID 149 refers to an
    /// item without sharpness. See the [module example](crate::equipment).
    ///
    /// # Errors
    ///
    /// Rejects the wrong direction, unsupported variants, an invalid field,
    /// trailing or missing bytes and messages over 16 KiB.
    pub fn decode(body: &'a [u8], source: Source) -> Result<Self, Error> {
        if body.len() > LIMIT {
            return Err(Error::Length);
        }
        let [0x86, 0, kind, input @ ..] = body else {
            return Err(Error::Message);
        };
        let mut r = Reader(input);
        let packet = match (*kind, source) {
            (16, _) => Self::HumanVisual {
                actor: actor(&mut r, source)?,
                visual: r.appearance()?,
            },
            (17, _) => Self::Clothing {
                actor: actor(&mut r, source)?,
                items: garments(&mut r)?,
            },
            (18, _) => {
                let owner = actor(&mut r, source)?;
                visuals(&mut r, owner)?
            }
            (19, _) => equip(&mut r, source)?,
            (120, _) => transfer(&mut r, source)?,
            (121, Source::Client) => {
                let action = ActionId(byte(&mut r)?);
                check(byte(&mut r)? == 0 && short(&mut r)? == 0)?;
                Self::Cancel(action)
            }
            (122, _) => tables::timed(&mut r, source)?,
            (125, Source::Server) => additions(&mut r)?,
            (126, Source::Server) => {
                let target = container(&mut r, source)?;
                check(
                    matches!(target, Container::Inventory(_) | Container::Object { .. })
                        && short(&mut r)? == 1,
                )?;
                Self::Remove {
                    target,
                    item: item_id(&mut r)?,
                }
            }
            (149, _) => tables::fields(&mut r, source)?,
            _ => return Err(Error::Message),
        };
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(packet)
    }
}
