//! Primary-player world entry and the three companion messages from Build 42.23.0.
//!
//! Decoders accept a single complete game envelope after RakNet reassembly.
//! The caller verifies the session phase and selects the saved character.
//!
//! # Examples
//!
//! ```
//! use protocol::connect::{Incoming, Request, time_sync_reply};
//! use protocol::login::{Error, PlayerSlot};
//! let body = [0x86, 0, 6, 0, 13];
//! let request = Request::decode(&body)?;
//! assert_eq!(request.slot, PlayerSlot(0));
//! assert_eq!(request.width, 13);
//! assert_eq!(Incoming::decode(&body)?, Incoming::PlayerConnect(request));
//! let reply = time_sync_reply(3, 5);
//! assert_eq!(&reply[3..11], &3_i64.to_be_bytes());
//! let sample = time_sync_reply(7, 5);
//! assert_eq!(Incoming::decode_at(&sample, 8)?, Incoming::TimeSync { client_time: 7 });
//! # Ok::<(), Error>(())
//! ```

use crate::{
    connected::OnlineId,
    login::{Error, PlayerSlot, take},
};

/// Three displayed perk levels for one remote survivor.
///
/// Use server-owned levels for `player`. The client form [`Incoming::SyncPerks`]
/// identifies a local slot and conveys no authority to award experience.
///
/// # Examples
///
/// ```
/// use protocol::{connect::RemotePerks, connected::OnlineId, login::Error};
/// let report = RemotePerks { player: OnlineId(4), sneak: 0, strength: 5, fitness: 2 };
/// let bytes = report.encode()?;
/// assert_eq!(&bytes[..5], &[0x86, 0, 209, 0, 4]);
/// assert_eq!(RemotePerks::decode(&bytes)?, report);
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RemotePerks {
    /// Online identity of the observed player, from 0 through 1023.
    pub player: OnlineId,
    /// Sneaking level from zero through ten.
    pub sneak: u8,
    /// Strength level from zero through ten.
    pub strength: u8,
    /// Fitness level from zero through ten.
    pub fitness: u8,
}

/// Reliable unordered server messages for game ID 209.
impl RemotePerks {
    /// Reads one complete observer `body`. See [`RemotePerks`].
    ///
    /// # Errors
    ///
    /// Rejects other envelopes, client-sized reports, truncated or extra
    /// bytes, invalid identities and levels outside zero through ten.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut input = body.strip_prefix(&[0x86, 0, 209]).ok_or(Error::Message)?;
        if input.len() != 14 {
            return Err(Error::Length);
        }
        let player = OnlineId(i16::from_be_bytes(take(&mut input)?));
        if !(0..1024).contains(&player.0) {
            return Err(Error::Index);
        }
        Ok(Self {
            player,
            sneak: level(&mut input)?,
            strength: level(&mut input)?,
            fitness: level(&mut input)?,
        })
    }

    /// Builds a complete observer update in network byte order. See [`RemotePerks`].
    ///
    /// # Errors
    ///
    /// Rejects an unaddressable player or any level above ten.
    pub fn encode(self) -> Result<[u8; 17], Error> {
        if !(0..1024).contains(&self.player.0) {
            return Err(Error::Index);
        }
        if [self.sneak, self.strength, self.fitness]
            .into_iter()
            .any(|v| v > 10)
        {
            return Err(Error::Field);
        }
        let [a, b] = self.player.0.to_be_bytes();
        Ok([
            0x86,
            0,
            209,
            a,
            b,
            0,
            0,
            0,
            self.sneak,
            0,
            0,
            0,
            self.strength,
            0,
            0,
            0,
            self.fitness,
        ])
    }
}

/// One primary player entering a loaded world. See the [module example](crate::connect).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// Local character slot, always zero for a decoded primary request.
    pub slot: PlayerSlot,
    /// Effective grid width in chunks, clamped to 12 through 20 on decoding.
    pub width: u8,
}

/// Parses the ordered entry request independently of its unordered companions.
impl Request {
    /// Returns the primary slot and normalized width from a complete `body`.
    ///
    /// See the [module example](crate::connect). The signed width has the
    /// same interpretation as the reference server's incoming byte.
    ///
    /// # Errors
    ///
    /// Rejects a different envelope, incorrect length or non-primary slot.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let fields = body.strip_prefix(&[0x86, 0, 6]).ok_or(Error::Message)?;
        let [slot, width] = *fields else {
            return Err(Error::Length);
        };
        let width = i8::from_be_bytes([width]).clamp(12, 20);
        Ok(Self {
            slot: primary(slot)?,
            width: u8::try_from(width).map_err(|_| Error::Field)?,
        })
    }
}

/// A checked client message at the world-entry boundary. See [crate::connect].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Incoming {
    /// Clock request, possibly carrying a cached server reading.
    TimeSync {
        /// Client monotonic reading in nanoseconds, echoed without conversion.
        client_time: i64,
    },
    /// Client-reported levels for display, independent of the authoritative save.
    SyncPerks {
        /// Local player who reported these levels.
        slot: PlayerSlot,
        /// Sneaking level from zero to ten inclusive.
        sneak: u8,
        /// Strength level from zero to ten inclusive.
        strength: u8,
        /// Fitness level from zero to ten inclusive.
        fitness: u8,
    },
    /// Ordered request to enter the world with a stored character.
    PlayerConnect(
        /// Validated slot and effective grid width.
        Request,
    ),
    /// Empty equipped radio list, the only captured initial variant.
    SyncEquippedRadioFreq {
        /// Local player who reported the empty list.
        slot: PlayerSlot,
    },
}

/// Dispatches the four envelopes without retaining or allocating message data.
impl Incoming {
    /// Decodes one complete client `body` in any arrival order. See [crate::connect].
    ///
    /// # Errors
    ///
    /// Rejects unknown ordinals, length mismatches, unsupported slots, invalid
    /// skill levels, nonzero server times or nonempty radio lists.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        Self::decode_at(body, 0)
    }

    /// Decodes `body` allowing clock resampling through `server_time` nanoseconds.
    ///
    /// Use the same nonnegative monotonic origin as [time_sync_reply]. An unordered
    /// sample may still carry an earlier server reading. The returned message
    /// never retains that untrusted value. See the [module example](crate::connect).
    ///
    /// # Errors
    ///
    /// Returns the same errors as [Self::decode] except that a cached server
    /// reading between zero and `server_time` inclusive is valid.
    pub fn decode_at(body: &[u8], server_time: i64) -> Result<Self, Error> {
        let [0x86, 0, id, fields @ ..] = body else {
            return Err(Error::Message);
        };
        let mut input = fields;
        let message = match id {
            6 => return Request::decode(body).map(Self::PlayerConnect),
            100 => {
                let client_time = i64::from_be_bytes(take(&mut input)?);
                if !(0..=server_time).contains(&i64::from_be_bytes(take(&mut input)?)) {
                    return Err(Error::Field);
                }
                Self::TimeSync { client_time }
            }
            209 => Self::SyncPerks {
                slot: primary(u8::from_be_bytes(take(&mut input)?))?,
                sneak: level(&mut input)?,
                strength: level(&mut input)?,
                fitness: level(&mut input)?,
            },
            210 => {
                let slot = primary(u8::from_be_bytes(take(&mut input)?))?;
                if take(&mut input)? != [0; 4] {
                    return Err(Error::Length);
                }
                Self::SyncEquippedRadioFreq { slot }
            }
            _ => return Err(Error::Message),
        };
        if !input.is_empty() {
            return Err(Error::Length);
        }
        Ok(message)
    }
}

/// Returns the primary character slot for the local player `index`.
///
/// # Errors
///
/// Rejects secondary players and negative or out-of-range byte values.
fn primary(index: u8) -> Result<PlayerSlot, Error> {
    match index {
        0 => Ok(PlayerSlot(0)),
        _ => Err(Error::Index),
    }
}

/// Consumes one signed level from `input` and returns its bounded value.
///
/// # Errors
///
/// Rejects a truncated integer or a value outside zero through ten.
fn level(input: &mut &[u8]) -> Result<u8, Error> {
    match i32::from_be_bytes(take(input)?) {
        value @ 0..=10 => u8::try_from(value).map_err(|_| Error::Field),
        _ => Err(Error::Field),
    }
}

/// Returns a reliable unordered clock reply for [`Incoming::TimeSync`].
///
/// Echo `client_time` exactly and supply `server_time` from the server's own
/// monotonic clock. Both readings are in nanoseconds. See [crate::connect].
pub fn time_sync_reply(client_time: i64, server_time: i64) -> [u8; 19] {
    let mut body = [0; 19];
    body[..3].copy_from_slice(&[0x86, 0, 100]);
    body[3..11].copy_from_slice(&client_time.to_be_bytes());
    body[11..].copy_from_slice(&server_time.to_be_bytes());
    body
}
