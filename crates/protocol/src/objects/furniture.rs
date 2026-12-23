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
        38928..=38929 => Ok(("filingcabinet", 15)),
        _ => Err(Error::Field),
    }
}

/// Writes first-placement state for an undamaged carton with the given `sprite` to `w`.
///
/// # Errors
///
/// Propagates failure to encode a fixed condition key or sound name.
fn write_carton(w: &mut Writer, sprite: SpriteId) -> Result<(), Error> {
    w.0.extend(THUMPABLE.to_be_bytes());
    w.int(20);
    w.int(sprite.0);
    w.int(1);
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
    w.utf("ZombieThumpGeneric")
}

/// Checks the fixed class-18 extension in `r` against the base `sprite`.
///
/// # Errors
///
/// Rejects truncation, different flags or health, mismatched sprite or sound,
/// extra data and condition tables outside the intact moveable subset.
fn read_carton(r: &mut Reader<'_>, sprite: SpriteId) -> Result<(), Error> {
    if u64::from_be_bytes(take(&mut r.0)?) != THUMPABLE
        || r.int()? != 20
        || r.int()? != sprite.0
        || r.int()? != 1
        || r.int()? != 1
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
    if keys != 3 || r.text()? != "ZombieThumpGeneric" {
        return Err(Error::Field);
    }
    Ok(())
}

/// Encoding and validation of one complete server notification.
impl Placement {
    /// Encodes an empty cardboard box or filing cabinet as an ordinary square object.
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

    /// Encodes the first placement of an intact generic carton as class 18.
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

    /// Writes shared object fields with the thumpable extension only for a `moved` carton.
    ///
    /// # Errors
    ///
    /// Rejects an invalid address or incompatible sprite and compartment.
    fn write(self, moved: bool) -> Result<Vec<u8>, Error> {
        let (kind, capacity) = compartment(self.sprite)?;
        if moved && (self.looted || kind != "cardboardbox") {
            return Err(Error::Field);
        }
        let Object { square, index } = self.object;
        square.validate()?;
        if index < 0 {
            return Err(Error::Index);
        }
        let mut w = Writer(Vec::with_capacity(
            41 + kind.len() + if moved { EXTENSION } else { 0 },
        ));
        w.0.extend(if moved { MOVED } else { PREFIX });
        w.int(self.sprite.0);
        w.0.extend(FLAGS);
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

    /// Decodes a first-placement class-18 carton `body` without allocating.
    ///
    /// See [the encoding example](Self::encode_moved_carton).
    ///
    /// # Errors
    ///
    /// Rejects other object classes, invalid addresses, unsupported sprites,
    /// any change to the fixed carton state, missing fields and trailing data.
    pub fn decode_moved_carton(body: &[u8]) -> Result<Self, Error> {
        Self::read(body, true)
    }

    /// Reads the full `body` and requires class 18 exactly when `moved` is set.
    ///
    /// # Errors
    ///
    /// Rejects unsupported object state, invalid coordinates or inconsistent lengths.
    fn read(body: &[u8], moved: bool) -> Result<Self, Error> {
        let prefix = if moved { MOVED } else { PREFIX };
        let mut r = Reader(body.strip_prefix(&prefix).ok_or(Error::Message)?);
        let sprite = SpriteId(r.int()?);
        let (kind, capacity) = compartment(sprite)?;
        if body.len() != 41 + kind.len() + if moved { EXTENSION } else { 0 } {
            return Err(Error::Length);
        }
        if take::<4>(&mut r.0)? != FLAGS || r.text()? != kind {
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
            if looted || kind != "cardboardbox" {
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
