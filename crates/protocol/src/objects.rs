//! Build 42 vehicle requests, square events and administrative messages.
//!
//! The caller verifies vehicle availability, loaded squares, object types and
//! permissions. Decoding a command never executes it. All messages include
//! the complete game envelope after transport reassembly.
//!
//! # Examples
//!
//! ```
//! use protocol::objects::{Request, Response, Square, VehicleId, VehicleFlags, VehicleRequest};
//! let body = [0x86, 0, 68, 0, 1, 0, 7, 0, 1];
//! let request = Request::decode(&body)?;
//! assert!(request == Request::Vehicles {
//!     first: VehicleRequest { id: VehicleId(7), flags: VehicleFlags::Full },
//!     second: None,
//! });
//! let square = Square { x: 10, y: 12, z: 0 };
//! assert_eq!(Response::AddBrokenGlass(square).encode()?.len(), 12);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::{
    connected::OnlineId,
    create::Reader,
    equipment::{Container, Item},
    login::{Error, take},
    world::Writer,
};

/// Wooden wall and barricade projections for introduced map squares.
pub mod construction;
mod door;
/// A checked door state claim. See [`DoorReport::decode`].
pub use door::{DoorReport, GarageReport};
mod opening;
/// Intact ordinary panes and attached curtain updates. See [WindowReport].
pub use opening::{WindowReport, curtain_state, floor_curtain_state};
/// Source-derived empty furniture placements for game ID 129.
pub mod furniture;
pub mod inspection;
mod labels;
/// A checked carton rename proposal. See [`CartonName`].
pub use labels::CartonName;
mod transfer;
/// Single-item transfers involving bags, vehicles, stationary slots or loose objects.
pub use transfer::{
    BagDeposit, BagRoute, BagTransfer, DepositSource, GroundBagTransfer, Pickup, StationPeer,
    StationTransfer, VehicleTransfer, reject_transfer, transfer_rejection,
};

/// Numeric world sprite identifier used by [Response::Sprite].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpriteId(
    /// Nonnegative server-selected sprite key.
    pub i32,
);

/// A non-PvP rectangle with a borrowed title. See [Request::Zone].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Zone<'a> {
    /// Ordered XY bounds followed by the opposite corner X2 and Y2.
    pub bounds: [i32; 4],
    /// Name borrowed for the lifetime of the envelope.
    pub title: &'a str,
}

/// Checked size computation for the zone wire record.
impl Zone<'_> {
    /// Returns width plus height in tiles.
    ///
    /// # Errors
    ///
    /// Rejects empty titles, unbounded coordinates and empty rectangles.
    fn size(self) -> Result<i32, Error> {
        let [x, y, u, v] = self.bounds;
        if self.bounds.iter().any(|n| !(0..65536).contains(n))
            || x >= u
            || y >= v
            || self.title.trim().is_empty()
            || self.title.len() > 256
            || self.title.chars().any(char::is_control)
        {
            return Err(Error::Field);
        }
        Ok(u - x + v - y)
    }
}

/// A vehicle key local to the current world. See [the example](crate::objects).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct VehicleId(
    /// Nonnegative game ID, excluding the missing-vehicle sentinel.
    pub i16,
);

/// The two captured request masks. See [VehicleRequest].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VehicleFlags {
    /// Request the full state of a vehicle.
    Full,
    /// Ask whether the vehicle is still relevant to this connection.
    Relevance,
}

/// One requested vehicle update. See [the example](crate::objects).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VehicleRequest {
    /// ID to resolve in the authoritative world.
    pub id: VehicleId,
    /// Observed update or relevance request.
    pub flags: VehicleFlags,
}

/// Decoding of one bounded vehicle entry.
impl VehicleRequest {
    /// Reads an ID and mask from `r`.
    ///
    /// # Errors
    ///
    /// Rejects IDs outside the client table, unrecognized masks and truncated pairs.
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let id = VehicleId(i16::from_be_bytes(take(&mut r.0)?));
        if !(0..i16::MAX).contains(&id.0) {
            return Err(Error::Index);
        }
        let flags = match i16::from_be_bytes(take(&mut r.0)?) {
            1 => VehicleFlags::Full,
            16384 => VehicleFlags::Relevance,
            _ => return Err(Error::Field),
        };
        Ok(Self { id, flags })
    }
}

/// A tile location within the supported world. See [the example](crate::objects).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Square {
    /// Horizontal X coordinate, zero through 65535.
    pub x: i32,
    /// Horizontal Y coordinate, zero through 65535.
    pub y: i32,
    /// Signed floor, −32 through 31.
    pub z: i8,
}

/// Encodes an ordinary inventory `item` as a world object on `square` (game ID 129).
///
/// Supply a complete, authoritative version-253 item with the instance ID
/// removed from the inventory. The dictionary entry and item-specific fields
/// must agree with the recipient's world. The codec checks their framing only.
/// The object `index` refers to the square's complete object list, `offset`
/// gives XYZ placement in tiles, and `drop_time` is the world age in hours.
///
/// Send the result on reliable ordered channel 1 after the inventory removal
/// and before transaction completion. The caller owns persistence and routing.
///
/// # Errors
///
/// Rejects invalid squares, negative indices or dictionary keys, the missing
/// item sentinel, item records outside 8 through 4096 bytes, offsets outside
/// 0 through 1, nonfinite numbers and negative world age.
///
/// # Examples
///
/// ```
/// use protocol::{
///     equipment::{Item, ItemId},
///     objects::{Square, floor_item},
/// };
/// let item = Item { registry: 17, id: ItemId(700), fields: &[0] };
/// let square = Square { x: 10, y: 12, z: 0 };
/// let body = floor_item(item, square, 3, [0.25, 0.5, 0.0], 12.5)?;
/// assert_eq!(body.len(), 64);
/// assert_eq!(&body[32..36], &700_i32.to_be_bytes());
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn floor_item(
    item: Item<'_>,
    square: Square,
    index: i32,
    offset: [f32; 3],
    drop_time: f64,
) -> Result<Vec<u8>, Error> {
    square.validate()?;
    if index < 0 || item.registry < 0 || item.id.0 == -1 {
        return Err(Error::Index);
    }
    if !drop_time.is_finite()
        || drop_time < 0.0
        || offset.iter().any(|value| !(0.0..=1.0).contains(value))
    {
        return Err(Error::Field);
    }
    if !(1..=4089).contains(&item.fields.len()) {
        return Err(Error::Length);
    }
    let size = 7 + item.fields.len();
    let mut w = Writer(Vec::with_capacity(56 + size));
    w.0.extend([0x86, 0, 129, 1, 6]);
    for value in offset {
        w.0.extend(value.to_be_bytes());
    }
    w.0.extend([0; 8]); // Two zero display offsets.
    w.int(i32::try_from(size).map_err(|_| Error::Length)?);
    w.0.extend(item.registry.to_be_bytes());
    w.0.push(0xff);
    w.int(item.id.0);
    w.0.extend_from_slice(item.fields);
    w.0.extend(drop_time.to_be_bytes());
    w.0.push(0); // No entity extension or extended placement.
    w.int(square.x);
    w.int(square.y);
    w.int(i32::from(square.z));
    w.int(index);
    w.0.extend([0, 1]); // Ordinary world item, outside the special-object list.
    Ok(w.0)
}

/// Updates the insertion `index` in a cached [`floor_item`] envelope.
///
/// Use this when a prior item was removed and `body` will be replayed on
/// a freshly loaded square. The caller verifies the item and its old slot
/// against the ordered square contents. No item or placement fields change.
///
/// # Errors
///
/// Leaves `body` untouched on a negative index, invalid envelope prefix,
/// unsupported object flags or inconsistent record length. Only the framing
/// of this cached server message is checked.
///
/// # Examples
///
/// ```
/// use protocol::objects::reindex_floor;
/// let mut body = *include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/objects-floor.bin"));
/// reindex_floor(&mut body, 1)?;
/// assert_eq!(&body[170..174], &1_i32.to_be_bytes());
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn reindex_floor(body: &mut [u8], index: i32) -> Result<(), Error> {
    if index < 0 {
        return Err(Error::Index);
    }
    if !body.starts_with(&[0x86, 0, 129, 1, 6]) {
        return Err(Error::Message);
    }
    let mut fields = Reader(body.get(25..).ok_or(Error::Length)?);
    let size = usize::try_from(fields.int()?).map_err(|_| Error::Length)?;
    if !(8..=4096).contains(&size) || body.len() != 56 + size {
        return Err(Error::Length);
    }
    if body.get(37 + size) != Some(&0) || !body.ends_with(&[0, 1]) {
        return Err(Error::Field);
    }
    body.get_mut(50 + size..54 + size)
        .ok_or(Error::Length)?
        .copy_from_slice(&index.to_be_bytes());
    Ok(())
}

/// Resolves the target of a primary player's container request (game ID 134).
///
/// The complete client `body` identifies either a corpse in the square's
/// static moving object list or an indexed container of a stationary
/// object. The latter form is source-derived. The caller must validate
/// the live target, reach and access before sharing any contents.
///
/// # Errors
///
/// Rejects a wrong envelope, nonzero slot, unsupported container type,
/// invalid square or index, truncated fields and trailing data.
///
/// # Examples
///
/// ```
/// use protocol::{equipment::Container, objects::requested_container};
/// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/equipment/request-body.bin"));
/// assert!(matches!(requested_container(body)?, Container::Body { index: 1, .. }));
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn requested_container(body: &[u8]) -> Result<Container, Error> {
    let mut fields = Reader(
        body.strip_prefix(&[0x86, 0, 134, 0, 0])
            .ok_or(Error::Message)?,
    );
    let [kind] = take(&mut fields.0)?;
    let Square { x, y, z } = Square::read(&mut fields)?;
    let square = [x, y, i32::from(z)];
    let index = i16::from_be_bytes(take(&mut fields.0)?);
    if index < 0 {
        return Err(Error::Index);
    }
    let target = match kind {
        1 => Container::Body { square, index },
        4 => {
            let slot = i16::from_be_bytes(take(&mut fields.0)?);
            if slot < 0 {
                return Err(Error::Index);
            }
            Container::Object {
                square,
                object: index,
                index: slot,
            }
        }
        _ => return Err(Error::Message),
    };
    if !fields.0.is_empty() {
        return Err(Error::Length);
    }
    Ok(target)
}

/// Common square coordinates shared by object messages.
impl Square {
    /// Checks the tile and floor bounds for this world.
    ///
    /// # Errors
    ///
    /// Rejects coordinates outside Ruzoid's supported map dimensions.
    fn validate(self) -> Result<(), Error> {
        if !(0..65536).contains(&self.x)
            || !(0..65536).contains(&self.y)
            || !(-32..=31).contains(&self.z)
        {
            return Err(Error::Field);
        }
        Ok(())
    }

    /// Reads a bounded square from `r`.
    ///
    /// # Errors
    ///
    /// Rejects truncated or out-of-world coordinates.
    fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let square = Self {
            x: r.int()?,
            y: r.int()?,
            z: i8::from_be_bytes(take(&mut r.0)?),
        };
        square.validate()?;
        Ok(square)
    }

    /// Appends this square to `w` after validation.
    ///
    /// # Errors
    ///
    /// Rejects invalid tile or floor values before appending any bytes.
    fn write(self, w: &mut Writer) -> Result<(), Error> {
        self.validate()?;
        w.int(self.x);
        w.int(self.y);
        w.0.extend(self.z.to_be_bytes());
        Ok(())
    }
}

/// A square and an index into its current object list. See [Response].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Object {
    /// Square containing the object.
    pub square: Square,
    /// Nonnegative index to check against the loaded square.
    pub index: i16,
}

/// Projects the custom light settings of a validated switch.
impl Object {
    /// Builds the initial reliable ID 214 of an independent table lamp.
    ///
    /// Supply the catalog's three `rgb` sprite channels. The stock lamp
    /// has a bulb and uses grid power, with no installed battery.
    ///
    /// # Errors
    ///
    /// Rejects invalid map coordinates, floor or object index.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::objects::{Object, Square};
    /// let lamp = Object { square: Square { x: 10772, y: 10274, z: 0 }, index: 3 };
    /// assert_eq!(lamp.table_lamp([181, 45, 70])?.len(), 56);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn table_lamp(self, rgb: [u8; 3]) -> Result<Vec<u8>, Error> {
        let [red, green, blue] = rgb.map(|channel| f32::from(channel) / 255.0);
        self.lamp(
            [true, true, false, false],
            Some("Base.LightBulb"),
            [0.0, 0.00025, red, green, blue],
        )
    }

    /// Serializes the switch `flags`, optional full `bulb` type and five `values`.
    ///
    /// # Errors
    ///
    /// Rejects invalid addresses, out-of-range floats and oversized names.
    fn lamp(
        self,
        flags: [bool; 4],
        bulb: Option<&str>,
        values: [f32; 5],
    ) -> Result<Vec<u8>, Error> {
        if self.index < 0 || values.iter().any(|x| !(0.0..=1.0).contains(x)) {
            return Err(Error::Field);
        }
        let mut w = Writer(vec![0x86, 0, 214, 1]);
        w.0.extend(self.index.to_be_bytes());
        self.square.write(&mut w)?;
        w.0.extend(flags.map(u8::from));
        w.0.push(u8::from(bulb.is_some()));
        if let Some(name) = bulb {
            w.utf(name)?;
        }
        for value in values {
            w.0.extend(value.to_be_bytes());
        }
        Ok(w.0)
    }
}

/// Client request borrowing any command from the envelope for `'a`.
///
/// See the [module example](crate::objects). Commands can contain secrets
/// and must never be logged or included in diagnostics.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Request<'a> {
    /// Proposed non-PvP zone requiring administrative authorization.
    Zone(
        /// Checked positive rectangle and title.
        Zone<'a>,
    ),
    /// Request to claim a protected rectangle.
    Claim {
        /// Claimed online ID to authenticate.
        player: OnlineId,
        /// Requested display name.
        title: &'a str,
        /// Tile X, Y, width and height in that order.
        rectangle: [i32; 4],
    },
    /// Start or stop inspecting an authorized remote survivor from primary slot zero.
    Inspect {
        /// True for start and false for stop.
        start: bool,
        /// Remote player to resolve against the active medical check.
        subject: OnlineId,
    },
    /// Up to two distinct vehicle requests. See [crate::vehicles::requests] for larger lists.
    Vehicles {
        /// First requested vehicle.
        first: VehicleRequest,
        /// Second request for the two-entry form.
        second: Option<VehicleRequest>,
    },
    /// Request the observed window-smashing action.
    SmashWindow(
        /// Target to verify against the square's object list.
        Object,
    ),
    /// Request placement of glass on a separate square.
    AddBrokenGlass(
        /// Proposed square for the debris.
        Square,
    ),
    /// Uninterpreted administrative input, including its initial slash.
    Command(
        /// Borrowed, bounded UTF-8 input.
        &'a str,
    ),
}

/// Parses the observed client forms without allocations or world side effects.
impl<'a> Request<'a> {
    /// Validates one complete `body` and returns the request it contains.
    ///
    /// See the [module example](crate::objects). Check all object references
    /// against current world state before mutating it.
    ///
    /// # Errors
    ///
    /// Rejects unsupported IDs, masks, list sizes and actions, inconsistent
    /// lengths, repeated vehicle IDs, invalid positions and indices, and
    /// malformed or oversized commands above the local 2048-byte cap.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let [0x86, hi, lo, fields @ ..] = body else {
            return Err(Error::Message);
        };
        let code = u16::from_be_bytes([*hi, *lo]);
        let mut r = Reader(fields);
        let request = match code {
            195 => {
                let bounds = [r.int()?, r.int()?, r.int()?, r.int()?];
                let size = r.int()?;
                let zone = Zone {
                    bounds,
                    title: r.text()?,
                };
                if size != zone.size()? || take(&mut r.0)? != [0] {
                    return Err(Error::Field);
                }
                Self::Zone(zone)
            }
            287 => {
                let player = OnlineId(i16::from_be_bytes(take(&mut r.0)?));
                let title = r.text()?;
                let rectangle = [r.int()?, r.int()?, r.int()?, r.int()?];
                let [x, y, w, h] = rectangle;
                if !(0..=1023).contains(&player.0)
                    || title.trim().is_empty()
                    || x < 0
                    || y < 0
                    || w <= 0
                    || h <= 0
                    || x.saturating_add(w) > 65536
                    || y.saturating_add(h) > 65536
                {
                    return Err(Error::Field);
                }
                Self::Claim {
                    player,
                    title,
                    rectangle,
                }
            }
            24 => {
                let start = match take(&mut r.0)? {
                    [0] => true,
                    [1] => false,
                    _ => return Err(Error::Field),
                };
                if take(&mut r.0)? != [0, 0] {
                    return Err(Error::Index);
                }
                let subject = OnlineId(i16::from_be_bytes(take(&mut r.0)?));
                if !(0..=1023).contains(&subject.0) {
                    return Err(Error::Index);
                }
                Self::Inspect { start, subject }
            }
            68 => {
                let mut entries = crate::vehicles::batch::<2>(&mut r)?;
                let first = entries.next().ok_or(Error::Length)?;
                let second = entries.next();
                Self::Vehicles { first, second }
            }
            89 => {
                if take(&mut r.0)? != [1] {
                    return Err(Error::Field);
                }
                let index = i16::from_be_bytes(take(&mut r.0)?);
                let square = Square::read(&mut r)?;
                if index < 0 || take(&mut r.0)? != [0] {
                    return Err(Error::Field);
                }
                Self::SmashWindow(Object { square, index })
            }
            137 => Self::AddBrokenGlass(Square::read(&mut r)?),
            113 => {
                let size = r.count(2048)?;
                let text = str::from_utf8(r.bytes(size)?).map_err(|_| Error::Field)?;
                if !text.starts_with('/')
                    || text.trim_end().len() < 2
                    || text.chars().any(char::is_control)
                {
                    return Err(Error::Field);
                }
                Self::Command(text)
            }
            _ => return Err(Error::Message),
        };
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(request)
    }
}

/// Server state or authorized event borrowing any notice text for `'a`.
///
/// # Examples
///
/// ```
/// use protocol::objects::{Object, Response, Square};
/// let object = Object { square: Square { x: 10, y: 12, z: 0 }, index: 3 };
/// assert_eq!(Response::SmashWindow(object).encode()?.len(), 16);
/// assert_eq!(Response::RemoveItem(object).encode()?.len(), 14);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub enum Response<'a> {
    /// Approved non-PvP zone, without a removal request.
    Zone(
        /// Server-verified zone record.
        Zone<'a>,
    ),
    /// Update a world light without a bulb item.
    Lamp {
        /// World light object.
        object: Object,
        /// Active, modifiable, uses battery and has battery flags.
        flags: [bool; 4],
        /// Power, delta and RGB components in the unit interval.
        values: [f32; 5],
    },
    /// Show feedback over a survivor.
    Halo {
        /// Player whose overhead display receives the notice.
        player: OnlineId,
        /// Notice contents.
        text: &'a str,
        /// Separator used by the client when combining lines.
        separator: &'a str,
    },
    /// Place a blood stain on the map.
    Stain {
        /// XYZ within the world in tiles.
        position: [f32; 3],
        /// Nonnegative effect selector.
        kind: i32,
        /// Separate square position in floating-point tiles.
        square: [f32; 3],
    },
    /// Display a blood impact without a named effect or extra flags.
    Splatter {
        /// XYZ of the hit in tiles.
        position: [f32; 3],
        /// Horizontal direction vector.
        direction: [f32; 2],
    },
    /// Replace a sprite by numeric ID without attachments.
    Sprite {
        /// Existing target on the loaded square.
        object: Object,
        /// New sprite identifier.
        sprite: SpriteId,
    },
    /// Update an overlay with the observed default color tuple.
    Overlay {
        /// Target of the overlay.
        object: Object,
        /// Server-selected sprite name, empty to remove an existing overlay.
        name: &'a str,
    },
    /// The current list of vehicle towing links is empty.
    EmptyTowing,
    /// Unregister a vehicle from the recipient's local world.
    VehicleRemove(
        /// Existing vehicle to remove, in the range 0 through 32,766.
        VehicleId,
    ),
    /// Apply the window smash to a known object.
    SmashWindow(
        /// Verified window location.
        Object,
    ),
    /// Deliver an unlocated notice to an authorized operator.
    AdminNotice(
        /// Server-selected notice text.
        &'a str,
    ),
    /// There are no safehouses, non-PvP zones, factions or designation zones.
    EmptyMetadata,
    /// Remove an item on an ordered square update stream.
    RemoveItem(
        /// Object at its index before removal.
        Object,
    ),
    /// Add debris on the verified square.
    AddBrokenGlass(
        /// Location of the glass, independent of the window location.
        Square,
    ),
}

/// Generation of one complete server envelope from authorized state.
impl Response<'_> {
    /// Returns the encoded update without a transport header. See [Response].
    ///
    /// # Errors
    ///
    /// Rejects invalid squares or indices, vehicle IDs outside 0 through 32,766, blank or
    /// control-bearing notices and UTF-8 text beyond the signed short limit.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut w = Writer(vec![0x86, 0]);
        match *self {
            Self::Zone(zone) => {
                w.0.push(195);
                for value in zone.bounds {
                    w.int(value);
                }
                w.int(zone.size()?);
                w.utf(zone.title)?;
                w.0.push(0);
            }
            Self::Lamp {
                object,
                flags,
                values,
            } => return object.lamp(flags, None, values),
            Self::Halo {
                player,
                text,
                separator,
            } => {
                if !(0..=1023).contains(&player.0) {
                    return Err(Error::Index);
                }
                w.0.push(21);
                w.0.extend(player.0.to_be_bytes());
                w.utf(text)?;
                w.utf(separator)?;
            }
            Self::Stain {
                position,
                kind,
                square,
            } => {
                if kind < 0 {
                    return Err(Error::Field);
                }
                w.0.push(94);
                write_position(&mut w, position)?;
                w.int(kind);
                write_position(&mut w, square)?;
            }
            Self::Splatter {
                position,
                direction,
            } => {
                if !direction.iter().all(|v| v.is_finite()) {
                    return Err(Error::Field);
                }
                w.0.extend([201, 0, 0]);
                write_position(&mut w, position)?;
                for component in direction {
                    w.0.extend(component.to_be_bytes());
                }
                w.0.extend([0; 3]);
            }
            Self::Sprite { object, sprite } => {
                if object.index < 0 || sprite.0 < 0 {
                    return Err(Error::Index);
                }
                object.square.validate()?;
                w.0.push(205);
                w.int(sprite.0);
                w.utf("")?;
                w.int(object.square.x);
                w.int(object.square.y);
                w.int(i32::from(object.square.z));
                w.int(i32::from(object.index));
                w.0.push(0);
            }
            Self::Overlay { object, name } => {
                if object.index < 0 {
                    return Err(Error::Field);
                }
                w.0.extend([211, 1]);
                w.0.extend(object.index.to_be_bytes());
                object.square.write(&mut w)?;
                w.utf(name)?;
                for _ in 0..4 {
                    w.0.extend((-1.0_f32).to_be_bytes());
                }
            }
            Self::EmptyTowing => {
                w.0.push(75);
                w.int(0);
            }
            Self::VehicleRemove(id) => {
                if !(0..i16::MAX).contains(&id.0) {
                    return Err(Error::Index);
                }
                w.0.push(76);
                w.0.extend(id.0.to_be_bytes());
            }
            Self::SmashWindow(object) => {
                if object.index < 0 {
                    return Err(Error::Index);
                }
                w.0.extend([89, 1]);
                w.0.extend(object.index.to_be_bytes());
                object.square.write(&mut w)?;
                w.0.push(0);
            }
            Self::AdminNotice(text) => {
                if text.trim().is_empty() || text.chars().any(char::is_control) {
                    return Err(Error::Field);
                }
                w.0.push(109);
                w.utf(text)?;
                for _ in 0..3 {
                    w.int(-1);
                }
            }
            Self::EmptyMetadata => {
                w.0.push(110);
                for _ in 0..4 {
                    w.int(0);
                }
            }
            Self::RemoveItem(object) => {
                if object.index < 0 {
                    return Err(Error::Index);
                }
                w.0.push(132);
                object.square.write(&mut w)?;
                w.0.extend(object.index.to_be_bytes());
            }
            Self::AddBrokenGlass(square) => {
                w.0.push(137);
                square.write(&mut w)?;
            }
        }
        Ok(w.0)
    }
}

/// Writes floating-point tile `position` to `w` in XYZ order.
///
/// # Errors
///
/// Rejects invalid floor or horizontal coordinates before writing.
fn write_position(w: &mut Writer, position: [f32; 3]) -> Result<(), Error> {
    let [x, y, z] = position;
    if !(0.0..65536.0).contains(&x) || !(0.0..65536.0).contains(&y) || !(-32.0..=31.0).contains(&z)
    {
        return Err(Error::Field);
    }
    for value in position {
        w.0.extend(value.to_be_bytes());
    }
    Ok(())
}
