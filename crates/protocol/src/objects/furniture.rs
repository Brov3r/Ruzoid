//! Single-square furniture with one empty, explored primary container.
//!
//! Both classes of game ID 129 are **UNVERIFIED** on the wire. Neither has
//! an inventory identity. A caller must separately establish the current
//! object order, placement rules and whether the client has loaded the square.
//!
//! # Examples
//!
//! ```
//! use protocol::objects::{Object, Response, SpriteId, Square, furniture::Placement};
//! let object = Object { square: Square { x: 4, y: 9, z: 0 }, index: 1 };
//! let placement = Placement { object, sprite: SpriteId(38928), looted: false };
//! let body = placement.encode()?;
//! let decoded = Placement::decode(&body)?;
//! assert_eq!(decoded.object, object);
//! // Removal uses the same address only if the object list is unchanged.
//! assert_eq!(Response::RemoveItem(object).encode()?.len(), 14);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use super::{Error, Object, Reader, SpriteId, Square, Writer, take};

/// Complete game marker, packet ID, serialized flag and ordinary object class.
const PREFIX: [u8; 5] = [0x86, 0, 129, 1, 0];

/// Complete game marker, packet ID, serialized flag and thumpable class.
const MOVED: [u8; 5] = [0x86, 0, 129, 1, 18];

/// Maximum health, closed sprite, hit threshold, object data, blocking, thumping and sound.
const THUMPABLE: u64 = 0x0000_0040_01c0_00a8;

/// Additional class-18 bytes between the compartment and the square.
const EXTENSION: usize = 97;

/// One Kahlua item-condition table with both values fixed at ten.
const CONDITION: usize = 57;

/// Mouseover outline, extended flags selecting containers, and one slot.
const FLAGS: [u8; 4] = [0x60, 0, 2, 1];

/// Placement of a supported single-tile object. See the [module example](super::furniture).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// Insertion address in the square's complete object list.
    pub object: Object,
    /// Build-specific sprite, including orientation when applicable.
    pub sprite: SpriteId,
    /// Whether the empty primary compartment has previously been looted.
    pub looted: bool,
}

/// Approved dynamic item names with their first-file sprite IDs in Build 42.23.0.
pub(crate) const BOXES: [(i32, &str); 15] = [
    (95248, "furniture_storage_02_16"),
    (95249, "furniture_storage_02_17"),
    (95250, "furniture_storage_02_18"),
    (95251, "furniture_storage_02_19"),
    (54307, "location_shop_greenes_01_35"),
    (5136, "carpentry_01_16"),
    (5139, "carpentry_01_19"),
    (193536, "location_military_generic_01_0"),
    (193537, "location_military_generic_01_1"),
    (193544, "location_military_generic_01_8"),
    (193545, "location_military_generic_01_9"),
    (95260, "furniture_storage_02_28"),
    (95261, "furniture_storage_02_29"),
    (95262, "furniture_storage_02_30"),
    (95263, "furniture_storage_02_31"),
];

/// Resolves the exact cursor key for a supported storage `sprite`.
///
/// Returns none for other furniture. Check the sprite against the current
/// authoritative object or carried item before accepting a cursor request.
///
/// # Examples
///
/// ```
/// use protocol::objects::{SpriteId, furniture::box_key};
/// assert_eq!(box_key(SpriteId(5136)), Some("carpentry_01_16"));
/// assert_eq!(box_key(SpriteId(5137)), None);
/// ```
pub fn box_key(sprite: SpriteId) -> Option<&'static str> {
    BOXES
        .iter()
        .find(|(id, _)| *id == sprite.0)
        .map(|(_, key)| *key)
}

/// Returns the required original face for a small chest `sprite`.
///
/// Other sprites return none. Check [box_key] separately to reject
/// unknown objects and compare the requested direction to this result.
///
/// # Examples
///
/// ```
/// use protocol::objects::{SpriteId, furniture::chest_face};
/// assert_eq!(chest_face(SpriteId(95260)), Some("S"));
/// assert_eq!(chest_face(SpriteId(95248)), None);
/// ```
pub fn chest_face(sprite: SpriteId) -> Option<&'static str> {
    match sprite.0 {
        95260 => Some("S"),
        95261 => Some("E"),
        95262 => Some("N"),
        95263 => Some("W"),
        _ => None,
    }
}

/// Selects class prefix, object flags and extra bytes for `sprite` when `moved`.
fn layout(sprite: SpriteId, moved: bool) -> ([u8; 5], [u8; 4], usize) {
    if !moved {
        (PREFIX, FLAGS, 0)
    } else if chest_face(sprite).is_some() {
        (PREFIX, [0x60, 0, 6, 1], CONDITION)
    } else {
        (MOVED, FLAGS, EXTENSION)
    }
}

/// Returns intact health for a supported `sprite` from weight and material.
///
/// # Errors
///
/// Rejects furniture outside the class-18 placement subset.
fn health(sprite: SpriteId) -> Result<i32, Error> {
    match sprite.0 {
        95248..=95251 => Ok(20),
        54307 => Ok(30),
        5136 | 5139 => Ok(112),
        193536 | 193537 | 193544 | 193545 => Ok(75),
        _ => Err(Error::Field),
    }
}

/// Returns the exact container type and capacity for a supported `sprite`.
///
/// These Build 42.23.0 sprite properties constrain both encoding and decoding.
///
/// # Errors
///
/// Rejects sprites outside the single-tile subset.
fn compartment(sprite: SpriteId) -> Result<(&'static str, i32), Error> {
    match sprite.0 {
        95248..=95251 => Ok(("cardboardbox", 25)),
        95260..=95263 => Ok(("locker", 10)),
        54307 => Ok(("smallcrate", 25)),
        5136 => Ok(("crate", 60)),
        5139 => Ok(("crate", 40)),
        193536 | 193537 | 193544 | 193545 => Ok(("militarycrate", 50)),
        38928..=38929 => Ok(("filingcabinet", 15)),
        _ => Err(Error::Field),
    }
}

/// Writes first-placement state for undamaged furniture with the given `sprite` to `w`.
///
/// # Errors
///
/// Rejects unsupported sprites or failure to encode a condition key or sound name.
fn write_carton(w: &mut Writer, sprite: SpriteId) -> Result<(), Error> {
    let blocking = chest_face(sprite).is_none();
    if blocking {
        w.0.extend(THUMPABLE.to_be_bytes());
        w.int(health(sprite)?);
        w.int(sprite.0);
        w.int(1);
    }
    w.int(1); // One object-data entry.
    w.0.push(0);
    w.utf("itemCondition")?;
    w.0.push(2);
    w.int(2);
    for key in ["value", "max"] {
        w.0.push(0);
        w.utf(key)?;
        w.0.push(1);
        w.0.extend(10.0_f64.to_be_bytes());
    }
    if blocking {
        w.utf("ZombieThumpGeneric")?;
    }
    Ok(())
}

/// Checks the moved object's condition in `r` and class-specific data for `sprite`.
///
/// # Errors
///
/// Rejects truncation, different flags or health, mismatched sprite or sound,
/// extra data and condition tables outside the intact moveable subset.
fn read_carton(r: &mut Reader<'_>, sprite: SpriteId) -> Result<(), Error> {
    let blocking = chest_face(sprite).is_none();
    if blocking
        && (u64::from_be_bytes(take(&mut r.0)?) != THUMPABLE
            || r.int()? != health(sprite)?
            || r.int()? != sprite.0
            || r.int()? != 1)
    {
        return Err(Error::Field);
    }
    if r.int()? != 1
        || take(&mut r.0)? != [0]
        || r.text()? != "itemCondition"
        || take(&mut r.0)? != [2]
        || r.int()? != 2
    {
        return Err(Error::Field);
    }
    let mut keys = 0;
    for _ in 0..2 {
        if take(&mut r.0)? != [0] {
            return Err(Error::Field);
        }
        keys |= match r.text()? {
            "value" => 1,
            "max" => 2,
            _ => return Err(Error::Field),
        };
        if take(&mut r.0)? != [1] || take(&mut r.0)? != 10.0_f64.to_be_bytes() {
            return Err(Error::Field);
        }
    }
    if keys != 3 || (blocking && r.text()? != "ZombieThumpGeneric") {
        return Err(Error::Field);
    }
    Ok(())
}

/// Encoding and validation of one complete server notification.
impl Placement {
    /// Encodes an empty supported container as an ordinary square object.
    ///
    /// The output contains the game envelope and no transport framing.
    /// See the [module example](super::furniture).
    ///
    /// # Errors
    ///
    /// Rejects unsupported sprites, out-of-bounds squares and negative indices.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        self.write(false)
    }

    /// Encodes placement of an intact box or crate as class 18 or a small chest as class 0.
    ///
    /// The new empty compartment is explored and has no loot history. The caller
    /// must rule out custom data, prior damage, components and stacked furniture.
    ///
    /// # Errors
    ///
    /// Rejects other sprites, a set looted flag, invalid squares and negative indices.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::objects::{Object, Square, SpriteId, furniture::Placement};
    /// let object = Object { square: Square { x: 8, y: 7, z: 0 }, index: 1 };
    /// let carton = Placement { object, sprite: SpriteId(95248), looted: false };
    /// let body = carton.encode_moved_carton()?;
    /// assert_eq!(Placement::decode_moved_carton(&body)?.object, object);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn encode_moved_carton(self) -> Result<Vec<u8>, Error> {
        self.write(true)
    }

    /// Writes shared object fields and condition data only for `moved` furniture.
    ///
    /// # Errors
    ///
    /// Rejects an invalid address or incompatible sprite and compartment.
    fn write(self, moved: bool) -> Result<Vec<u8>, Error> {
        let (kind, capacity) = compartment(self.sprite)?;
        if moved && self.looted {
            return Err(Error::Field);
        }
        let Object { square, index } = self.object;
        square.validate()?;
        if index < 0 {
            return Err(Error::Index);
        }
        let (prefix, flags, extra) = layout(self.sprite, moved);
        let mut w = Writer(Vec::with_capacity(41 + kind.len() + extra));
        w.0.extend(prefix);
        w.int(self.sprite.0);
        w.0.extend(flags);
        w.utf(kind)?;
        w.0.extend([1, 0, 0, u8::from(self.looted)]);
        w.int(capacity);
        if moved {
            write_carton(&mut w, self.sprite)?;
        }
        w.int(square.x);
        w.int(square.y);
        w.int(i32::from(square.z));
        w.int(i32::from(index));
        w.0.extend([u8::from(moved), 0]);
        Ok(w.0)
    }

    /// Decodes a complete ordinary class-0 server `body` without allocating.
    ///
    /// See the [module example](super::furniture).
    ///
    /// # Errors
    ///
    /// Rejects other classes, unsupported sprites, mismatched type or capacity,
    /// unexplored or nonempty compartments, noncanonical flags, invalid squares,
    /// indices outside 0–32767, truncation and trailing bytes.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        Self::read(body, false)
    }

    /// Decodes the first placement `body` for a box, crate or small chest without allocating.
    ///
    /// See [the encoding example](Self::encode_moved_carton).
    ///
    /// # Errors
    ///
    /// Rejects other object classes, invalid addresses, unsupported sprites,
    /// any change to the fixed furniture state, missing fields and trailing data.
    pub fn decode_moved_carton(body: &[u8]) -> Result<Self, Error> {
        Self::read(body, true)
    }

    /// Reads the full `body` with class and flags selected by the sprite and `moved`.
    ///
    /// # Errors
    ///
    /// Rejects unsupported object state, invalid coordinates or inconsistent lengths.
    fn read(body: &[u8], moved: bool) -> Result<Self, Error> {
        let (header, bytes) = body.split_at_checked(PREFIX.len()).ok_or(Error::Length)?;
        let mut r = Reader(bytes);
        let sprite = SpriteId(r.int()?);
        let (prefix, flags, extra) = layout(sprite, moved);
        if header != prefix {
            return Err(Error::Message);
        }
        let (kind, capacity) = compartment(sprite)?;
        if body.len() != 41 + kind.len() + extra {
            return Err(Error::Length);
        }
        if take::<4>(&mut r.0)? != flags || r.text()? != kind {
            return Err(Error::Field);
        }
        let looted = match take(&mut r.0)? {
            [1, 0, 0, value @ 0..=1] => value == 1,
            _ => return Err(Error::Field),
        };
        if r.int()? != capacity {
            return Err(Error::Field);
        }
        if moved {
            if looted {
                return Err(Error::Field);
            }
            read_carton(&mut r, sprite)?;
        }
        let square = Square {
            x: r.int()?,
            y: r.int()?,
            z: i8::try_from(r.int()?).map_err(|_| Error::Field)?,
        };
        square.validate()?;
        let index = i16::try_from(r.int()?).map_err(|_| Error::Index)?;
        if index < 0 {
            return Err(Error::Index);
        }
        if r.0 != [u8::from(moved), 0] {
            return Err(Error::Field);
        }
        Ok(Self {
            object: Object { square, index },
            sprite,
            looted,
        })
    }
}
