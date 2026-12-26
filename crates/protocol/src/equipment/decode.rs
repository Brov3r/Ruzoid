//! Direction-aware decoding with bounded reads for every dynamic field.

use super::*;
use crate::login::take;

#[path = "bandage.rs"]
mod bandage;
/// Checked self-treatment arguments for the primary player.
pub use bandage::{ApplyBandage, Dressing};
#[path = "handcraft.rs"]
mod handcraft;
#[path = "object_action.rs"]
mod object_action;
/// Authenticated requests targeting a stationary object or a farming square.
pub use object_action::{ObjectAction, ObjectActionKind, PlowAction};
#[path = "tables.rs"]
mod tables;

/// Returns the action reference and building window requested by `player` in `body`.
///
/// The caller still checks the current pane, approach tile and free hands.
///
/// # Errors
///
/// Rejects an incomplete or oversized game message, a foreign character,
/// a different action, an invalid square or any vehicle part.
///
/// # Examples
///
/// ```
/// use protocol::{connected::OnlineId, equipment::{ActionId, smash_window}};
/// let request = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
///     "/tests/fixtures/equipment/window-smash.bin"));
/// let (reference, window) = smash_window(request, OnlineId(0))?;
/// assert_eq!(reference, ActionId(4));
/// assert_eq!(window.index, 2);
/// # Ok::<(), protocol::equipment::Error>(())
/// ```
pub fn smash_window(
    body: &[u8],
    player: OnlineId,
) -> Result<(ActionId, crate::objects::Object), Error> {
    let Packet::TimedRequest {
        action,
        kind: "ISSmashWindow",
        arguments,
        ..
    } = Packet::decode(body, Source::Client)?
    else {
        return Err(Error::Message);
    };
    let mut r = Reader(arguments);
    check(r.int()? == 3)?;
    argument(&mut r, "character", 8)?;
    check(short(&mut r)? == player.0 && byte(&mut r)? == 0)?;
    argument(&mut r, "window", 7)?;
    check(byte(&mut r)? == 1)?;
    let index = index(&mut r)?;
    let [x, y, z] = square(&mut r)?;
    let z = i8::try_from(z).map_err(|_| Error::Field)?;
    argument(&mut r, "vehiclePart", 27)?;
    check(r.0.is_empty())?;
    Ok((
        action,
        crate::objects::Object {
            square: crate::objects::Square { x, y, z },
            index,
        },
    ))
}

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

/// Locates optional hand visuals within a framed version-253 item.
impl<'a> Item<'a> {
    /// Borrows the saved visual repeated by ID 19, or returns absence for a plain item.
    ///
    /// The common item header precedes any subtype data. Only the use count
    /// and condition fields can consume bytes before the visual.
    ///
    /// # Errors
    ///
    /// Rejects missing flags, truncated fields and invalid visual data.
    pub(super) fn hand_visual(&self) -> Result<Option<&'a [u8]>, Error> {
        let mut reader = Reader(self.fields);
        let flags = byte(&mut reader)?;
        if flags & 8 == 0 {
            return Ok(None);
        }
        if flags & 1 != 0 {
            reader.int()?;
        }
        if flags & 4 != 0 {
            byte(&mut reader)?;
        }
        let start = reader.0;
        reader.body_item()?;
        Ok(Some(reader.consumed(start)?))
    }
}

/// Decodes both reported identities and server representations of the hand slots.
impl<'a> Hands<'a> {
    /// Decodes a complete ID 19 `body` from `source`. See [Hands].
    ///
    /// # Errors
    ///
    /// Rejects invalid actors, truncated or oversized bodies, invalid status
    /// combinations, duplicate item records, mismatched visuals and trailing data.
    pub fn decode(body: &'a [u8], source: Source) -> Result<Self, Error> {
        let mut r = Reader(body.strip_prefix(&[0x86, 0, 19]).ok_or(Error::Message)?);
        let id = short(&mut r)?;
        let result = match source {
            Source::Client => {
                let slot = |n| (n != -1).then_some(ItemId(n));
                let primary = slot(r.int()?);
                let secondary = slot(r.int()?);
                check(id == 0 || (id == -1 && primary.is_none() && secondary.is_none()))?;
                Self::Report {
                    assigned: id == 0,
                    primary,
                    secondary,
                }
            }
            Source::Server => {
                check((0..1024).contains(&id))?;
                let mut read_slot = |primary: Option<Item<'a>>| match byte(&mut r)? {
                    0 => Ok(None),
                    1 => {
                        let held = item(&mut r)?;
                        check(primary.is_none_or(|p| p.id != held.id))?;
                        let visual = held.hand_visual()?;
                        check(flag(&mut r)? == visual.is_some())?;
                        if let Some(expected) = visual {
                            check(r.bytes(expected.len())? == expected)?;
                        }
                        Ok(Some(held))
                    }
                    2 if primary.is_some() => Ok(primary),
                    _ => Err(Error::Field),
                };
                let primary = read_slot(None)?;
                Self::State {
                    player: OnlineId(id),
                    primary,
                    secondary: read_slot(primary)?,
                }
            }
        };
        check(r.0.is_empty())?;
        Ok(result)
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

/// Reads one surface from `r`, returning cleanliness and optional garment condition.
///
/// The clothing flag controls the last twelve bytes. A bag ends at the flag.
///
/// # Errors
///
/// Rejects truncation, invalid flags or fractions, recorded tailoring patches
/// and negative condition. A dirty surface still consumes every remaining field.
fn surface(r: &mut Reader<'_>) -> Result<(bool, Option<i32>), Error> {
    let mut clean = true;
    for _ in 0..18 {
        for _ in 0..4 {
            clean &= !flag(r)?;
        }
        clean &= r.number(0.0, 1.0)? == 0.0;
        clean &= r.number(0.0, 1.0)? == 0.0;
    }
    check(byte(r)? == 0)?;
    if !flag(r)? {
        return Ok((clean, None));
    }
    clean &= r.number(0.0, 100.0)? == 0.0;
    clean &= r.number(0.0, 100.0)? == 0.0;
    let condition = r.int()?;
    check(condition >= 0)?;
    Ok((clean, Some(condition)))
}

/// Returns the optional primary weapon ID and blood level at the end of `r`.
///
/// # Errors
///
/// Rejects truncation, invalid presence flags, reserved IDs and invalid percentages.
fn weapon_surface(r: &mut Reader<'_>) -> Result<Option<(ItemId, f32)>, Error> {
    if flag(r)? {
        Ok(Some((item_id(r)?, r.number(0.0, 100.0)?)))
    } else {
        Ok(None)
    }
}

/// Compares ID 18 `body` with clean `layers` and an optional primary `weapon`.
///
/// Each expected layer gives the initial garment condition or absence for a bag.
/// A mismatch still validates all client fields before returning false.
///
/// # Errors
///
/// Rejects non-primary slots, invalid or excessive layer lists, malformed weapon
/// details, truncation and trailing bytes.
pub(crate) fn matches_pristine(
    body: &[u8],
    mut layers: impl ExactSizeIterator<Item = Option<i32>>,
    weapon: Option<ItemId>,
) -> Result<bool, Error> {
    let [0x86, 0, 18, 0, 0, count, input @ ..] = body else {
        return Err(Error::Message);
    };
    let count = usize::from(*count);
    if count > LIST_LIMIT || body.len() > LIMIT {
        return Err(Error::Length);
    }
    let mut r = Reader(input);
    let mut matches = layers.len() == count;
    for _ in 0..count {
        let (clean, condition) = surface(&mut r)?;
        matches &= layers.next() == Some(condition) && clean;
    }
    matches &= weapon_surface(&mut r)? == weapon.map(|id| (id, 0.));
    if !r.0.is_empty() {
        return Err(Error::Length);
    }
    Ok(matches)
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
        let (_, condition) = surface(&mut Reader(layer))?;
        check(condition.is_some())?;
    }
    let weapon = weapon_surface(r)?;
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
    check(action.0 != 0)?;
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
        (Container::Object { .. }, Container::Object { .. } | Container::Floor(_))
            if from != to && item.0 > 0 => {}
        _ => return Err(Error::Unsupported),
    }
    let phase = transfer_phase(r, source, state)?;
    Ok(Packet::Transfer {
        action,
        phase,
        actor: owner,
        item,
        from,
        to,
    })
}

/// Resolves the shared transaction `state` and consumes the options in `r`.
///
/// # Errors
///
/// Rejects unsupported options for `source` or malformed server durations.
fn transfer_phase(r: &mut Reader<'_>, source: Source, state: u8) -> Result<Phase, Error> {
    match (source, state, byte(r)?) {
        (Source::Client, 1, 0) => Ok(Phase::Request),
        (Source::Server, 2, 4) => Ok(Phase::Accepted(duration(r, false)?)),
        (Source::Server, 3, 4) => Ok(Phase::Done(duration(r, false)?)),
        _ => Err(Error::Unsupported),
    }
}

/// Bounded two-entry parsing, independent of the single-entry codec.
impl StationPair {
    /// Checks the entire ID 120 `body` from `source`. See [the example](Self).
    ///
    /// # Errors
    ///
    /// Rejects wrong lengths, phases, repeated IDs, mismatched endpoints,
    /// foreign player references and every entry count except two.
    pub fn decode(body: &[u8], source: Source) -> Result<Self, Error> {
        let expected = match source {
            Source::Client => 54,
            Source::Server => 62,
        };
        if body.len() != expected {
            return Err(Error::Length);
        }
        let mut r = Reader(body.strip_prefix(&[0x86, 0, 120]).ok_or(Error::Message)?);
        let action = ActionId(byte(&mut r)?);
        let state = byte(&mut r)?;
        let owner = actor(&mut r, source)?;
        check(action.0 != 0 && r.int()? == 2)?;
        let first = item_id(&mut r)?;
        let from = container(&mut r, source)?;
        let to = container(&mut r, source)?;
        let (target, deposit) = match (from, to) {
            (Container::Inventory(id), slot @ Container::Object { .. }) if id == owner => {
                (slot, true)
            }
            (slot @ Container::Object { .. }, Container::Inventory(id)) if id == owner => {
                (slot, false)
            }
            _ => return Err(Error::Unsupported),
        };
        let second = item_id(&mut r)?;
        check(first.0 > 0 && second.0 > 0 && first != second)?;
        check(container(&mut r, source)? == from && container(&mut r, source)? == to)?;
        let phase = transfer_phase(&mut r, source, state)?;
        check(r.0.is_empty())?;
        Ok(Self {
            action,
            actor: owner,
            items: [first, second],
            target,
            deposit,
            phase,
        })
    }
}

/// Reads server additions from `r`, retaining item payloads by reference.
///
/// # Errors
///
/// Rejects unsupported containers, empty lists outside stationary objects,
/// excessive counts, malformed items and repeated identities.
fn additions<'a>(r: &mut Reader<'a>) -> Result<Packet<'a>, Error> {
    let target = container(r, Source::Server)?;
    if matches!(target, Container::Floor(_)) {
        return Err(Error::Unsupported);
    }
    let count = r.count(LIST_LIMIT)?;
    if (count == 0 && !matches!(target, Container::Object { .. })) || count > r.0.len() / 16 {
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
    /// Decodes the short unequip preceding a drop or placement by `player`.
    ///
    /// A valid client `body` only requests removal from equipment. Require
    /// current ownership and a held instance before scheduling the action.
    /// No item transfer or destination is authorized by the reason string.
    ///
    /// # Errors
    ///
    /// Rejects mismatched actors, invalid references, unsupported initial
    /// times or reasons, malformed fields, truncation and extra bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Error, Unequip}};
    /// fn release_before_transfer(body: &[u8], actor: OnlineId) -> Result<Unequip, Error> {
    ///     Unequip::decode_transfer(body, actor)
    /// }
    /// ```
    pub fn decode_transfer(body: &[u8], player: OnlineId) -> Result<Self, Error> {
        if !matches!(body.len(), 100 | 101) {
            return Err(Error::Length);
        }
        let (action, item, mut r) = item_action(body, player, "ISUnequipAction", 4)?;
        argument(&mut r, "maxTimeInit", 2)?;
        check(take(&mut r.0)? == 1.0_f64.to_be_bytes())?;
        argument(&mut r, "reason", 1)?;
        check(matches!(r.text()?, "drop" | "place") && r.0.is_empty())?;
        Ok(Self { action, item })
    }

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
        let (action, item, mut r) = item_action(body, player, "ISUnequipAction", 4)?;
        argument(&mut r, "maxTimeInit", 2)?;
        check(take(&mut r.0)? == 50.0_f64.to_be_bytes())?;
        argument(&mut r, "reason", 27)?;
        check(r.0.is_empty())?;
        Ok(Self { action, item })
    }
}

/// Validates the captured wear request without interpreting a script.
impl Wear {
    /// Decodes a complete ID 122 `body` for the authenticated `player`.
    ///
    /// The caller must still check [crate::character::Inventory::can_wear].
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, unnamed or extra arguments, the wrong sender,
    /// an unsupported action or container, and an empty item reference.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{ActionId, ItemId, Wear}};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/equipment/wear.bin"));
    /// let request = Wear::decode(body, OnlineId(4))?;
    /// assert_eq!(request.action, ActionId(9));
    /// assert_eq!(request.item, ItemId(700));
    /// # Ok::<(), protocol::equipment::Error>(())
    /// ```
    pub fn decode(body: &[u8], player: OnlineId) -> Result<Self, Error> {
        if body.len() != 60 {
            return Err(Error::Length);
        }
        let (action, item, r) = item_action(body, player, "ISWearClothing", 2)?;
        check(r.0.is_empty())?;
        Ok(Self { action, item })
    }
}

/// Resolves only the observed hand argument combinations.
impl Equip {
    /// Decodes a complete ID 122 `body` for the authenticated `player`.
    ///
    /// Check the item's ownership and eligibility before starting any action.
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, actor, references, keys, tags, hand flags
    /// or values outside the captured initial time and null activation option.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Equip, Hand}};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/equipment/hand-both.bin"));
    /// let request = Equip::decode(body, OnlineId(4))?;
    /// assert_eq!(request.hand, Hand::Both);
    /// # Ok::<(), protocol::equipment::Error>(())
    /// ```
    pub fn decode(body: &[u8], player: OnlineId) -> Result<Self, Error> {
        Self::for_owner(body, player, |_| false)
    }

    /// Decodes `body` for `player`, accepting both flags only if `two_handed`
    /// confirms a matching owned weapon.
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, actor, action fields or an unsupported hand pair.
    pub(crate) fn for_owner(
        body: &[u8],
        player: OnlineId,
        two_handed: impl FnOnce(ItemId) -> bool,
    ) -> Result<Self, Error> {
        if body.len() != 129 {
            return Err(Error::Length);
        }
        let (action, item, mut r) = item_action(body, player, "ISEquipWeaponAction", 6)?;
        argument(&mut r, "maxTimeInit", 2)?;
        check(take(&mut r.0)? == 50.0_f64.to_be_bytes())?;
        argument(&mut r, "primary", 5)?;
        let primary = flag(&mut r)?;
        argument(&mut r, "twoHands", 5)?;
        let hand = match (primary, flag(&mut r)?) {
            (true, false) => Hand::Primary,
            (false, false) => Hand::Secondary,
            (false, true) => Hand::Both,
            (true, true) if two_handed(item) => Hand::Both,
            (true, true) => return Err(Error::Unsupported),
        };
        argument(&mut r, "alwaysTurnOn", 27)?;
        check(r.0.is_empty())?;
        Ok(Self { action, item, hand })
    }
}

/// Restricts source-derived furniture requests to the primary player's cursor path.
impl<'a> Furniture<'a> {
    /// Decodes a complete ID 122 `body` for the authenticated `player`.
    ///
    /// The returned request borrows text from `body`. The client cursor table
    /// is checked structurally and discarded. Its contents cannot authorize
    /// movement. Literal action and argument names remain UNVERIFIED on wire.
    ///
    /// # Errors
    ///
    /// Rejects invalid actors, references, argument order, sprite identifiers,
    /// facing or target combinations, inconsistent tiles, unsupported tables,
    /// incomplete or trailing data and envelopes over 16 KiB.
    ///
    /// # Examples
    ///
    /// The sanitized object sample retains the table structure but redacts
    /// the action and key names. It cannot authorize a furniture request.
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Furniture, Packet, Source}};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/equipment/object.bin"));
    /// assert!(matches!(Packet::decode(body, Source::Client)?, Packet::TimedRequest { .. }));
    /// assert!(Furniture::decode(body, OnlineId(4)).is_err());
    /// # Ok::<(), protocol::equipment::Error>(())
    /// ```
    pub fn decode(body: &'a [u8], player: OnlineId) -> Result<Self, Error> {
        if !body.starts_with(&[0x86, 0, 122]) {
            return Err(Error::Message);
        }
        let Packet::TimedRequest {
            action,
            kind: "ISMoveablesAction",
            arguments,
            ..
        } = Packet::decode(body, Source::Client)?
        else {
            return Err(Error::Unsupported);
        };
        let mut r = Reader(arguments);
        check(r.int()? == 8)?;
        argument(&mut r, "character", 8)?;
        check(short(&mut r)? == player.0 && byte(&mut r)? == 0)?;
        argument(&mut r, "square", 13)?;
        let tile = square(&mut r)?;
        argument(&mut r, "mode", 1)?;
        let operation = r.text()?;
        argument(&mut r, "origSpriteName", 1)?;
        let sprite = r.text()?;
        check(
            !sprite.is_empty()
                && sprite
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
        )?;
        let mut object = || {
            argument(&mut r, "object", 7)?;
            check(byte(&mut r)? == 1)?;
            let id = index(&mut r)?;
            check(square(&mut r)? == tile)?;
            Ok::<_, Error>(id)
        };
        let target = match operation {
            "pickup" => Some(FurnitureMode::Pickup(object()?)),
            "rotate" => Some(FurnitureMode::Rotate(object()?)),
            "place" => {
                argument(&mut r, "object", 27)?;
                None
            }
            _ => return Err(Error::Unsupported),
        };
        check(byte(&mut r)? == 1 && r.text()? == "direction")?;
        let direction = match byte(&mut r)? {
            1 => {
                let face = r.text()?;
                check(matches!(face, "N" | "W" | "S" | "E"))?;
                Some(face)
            }
            27 if operation != "rotate" => None,
            _ => return Err(Error::Unsupported),
        };
        let mode = if let Some(target) = target {
            argument(&mut r, "item", 27)?;
            target
        } else {
            argument(&mut r, "item", 6)?;
            check(container(&mut r, Source::Client)? == Container::Inventory(Actor::Primary))?;
            FurnitureMode::Place(item_id(&mut r)?)
        };
        // Packet::decode already consumed the entire eighth value as a bounded table.
        argument(&mut r, "moveCursor", 3)?;
        Ok(Self {
            action,
            square: tile,
            mode,
            sprite,
            direction,
        })
    }
}

/// Reads the shared character and item arguments of an equipment request.
///
/// Validates `body` against `player`, action `kind` and total argument `count`.
/// Returns the reference, item ID and a reader over the remaining arguments.
///
/// # Errors
///
/// Rejects invalid framing, identity, primary slot or argument layout.
fn item_action<'a>(
    body: &'a [u8],
    player: OnlineId,
    kind: &str,
    count: i32,
) -> Result<(ActionId, ItemId, Reader<'a>), Error> {
    let [0x86, 0, 122, id, 1, 0, 0, args @ ..] = body else {
        return Err(Error::Message);
    };
    check(*id != 0 && (0..1024).contains(&player.0))?;
    let mut r = Reader(args);
    check(r.text()? == kind && r.text()?.is_empty() && r.int()? == count)?;
    argument(&mut r, "character", 8)?;
    check(short(&mut r)? == player.0 && byte(&mut r)? == 0)?;
    argument(&mut r, "item", 6)?;
    check(container(&mut r, Source::Client)? == Container::Inventory(Actor::Primary))?;
    Ok((ActionId(*id), item_id(&mut r)?, r))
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
            (19, _) => {
                return match Hands::decode(body, source)? {
                    Hands::Report {
                        assigned,
                        primary,
                        secondary: None,
                    } => Ok(Self::EquipRequest { assigned, primary }),
                    Hands::State {
                        player,
                        primary,
                        secondary: None,
                    } => Ok(Self::Equip { player, primary }),
                    _ => Err(Error::Unsupported),
                };
            }
            (120, _) => transfer(&mut r, source)?,
            (121, Source::Client) => {
                let action = ActionId(byte(&mut r)?);
                check(action.0 != 0 && byte(&mut r)? == 0 && short(&mut r)? == 0)?;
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
