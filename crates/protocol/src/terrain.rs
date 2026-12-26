//! Base terrain requests and sparse saved object state.
//!
//! # Examples
//!
//! ```
//! use protocol::terrain::Request;
//! let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/zip-one.bin"));
//! let request = Request::decode(body)?;
//! assert_eq!(request.reply().map(|bytes| bytes.len()), Some(12));
//! # Ok::<(), protocol::login::Error>(())
//! ```
use crate::{login::Error, objects::Object};

/// Encodes one ID 215 snapshot of known ground-floor window locks in `chunk`.
///
/// Each entry in `windows` pairs an absolute object address with its locked
/// flag. Supply one record per tile in increasing local Y then X order.
///
/// # Errors
///
/// Rejects empty or oversized lists, invalid chunks, repeated or unsorted
/// squares, objects outside the chunk and unsupported floors or indices.
///
/// # Examples
///
/// ```
/// use protocol::{objects::{Object, Square}, terrain::window_locks};
/// let pane = Object { square: Square { x: 10, y: 17, z: 0 }, index: 2 };
/// assert_eq!(window_locks([1, 2], &[(pane, false)])?.len(), 20);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn window_locks(chunk: [i32; 2], windows: &[(Object, bool)]) -> Result<Vec<u8>, Error> {
    encode_locks(
        chunk,
        windows
            .iter()
            .map(|&(object, locked)| (object, LockState::Window(locked))),
    )
}

/// One verified state in a ground-floor ID 215 snapshot. See [object_locks].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LockState {
    /// Window state has no pane damage or glass fields.
    Window(
        /// True if the window is locked.
        bool,
    ),
    /// Saved state of an ordinary single door.
    Door {
        /// Whether the open sprite should be shown.
        open: bool,
        /// Whether the door is locked.
        locked: bool,
        /// Whether a key controls the current lock.
        locked_by_key: bool,
        /// Stored key identity, or −1 for no assigned key.
        key_id: i32,
    },
}

/// Encodes known door and window `states` for one 8-tile `chunk` in ID 215.
///
/// Supply absolute tile coordinates in increasing Y then X order.
///
/// # Errors
///
/// Rejects empty or oversized lists, repeated or unsorted tiles, wrong chunks,
/// unsupported floors or indices and invalid ordinary-door flags or key IDs.
///
/// # Examples
///
/// ```
/// use protocol::{objects::{Object, Square}, terrain::{LockState, object_locks}};
/// let door = Object { square: Square { x: 15, y: 23, z: 0 }, index: 3 };
/// let lock = LockState::Door { open: false, locked: true, locked_by_key: true, key_id: 1 };
/// assert_eq!(object_locks([1, 2], &[(door, lock)])?.len(), 26);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn object_locks(chunk: [i32; 2], states: &[(Object, LockState)]) -> Result<Vec<u8>, Error> {
    encode_locks(chunk, states.iter().copied())
}

/// Writes one ordered list of `states` for `chunk` without an intermediate collection.
///
/// # Errors
///
/// Returns the address, length and state errors described by [object_locks].
fn encode_locks(
    chunk: [i32; 2],
    states: impl ExactSizeIterator<Item = (Object, LockState)>,
) -> Result<Vec<u8>, Error> {
    if !(1..=64).contains(&states.len()) {
        return Err(Error::Length);
    }
    let mut body = Vec::with_capacity(9 + states.len() * 17);
    body.extend([0x86, 0, 215]);
    for axis in chunk {
        if !(0..8192).contains(&axis) {
            return Err(Error::Field);
        }
        body.extend(i16::try_from(axis).map_err(|_| Error::Field)?.to_be_bytes());
    }
    let mut previous = -1;
    for (object, state) in states {
        let tile = [object.square.x, object.square.y];
        if object.square.z != 0
            || !matches!(object.index, 2 | 3)
            || tile.map(|v| v.div_euclid(8)) != chunk
        {
            return Err(Error::Field);
        }
        let [x, y] = tile.map(|v| v.rem_euclid(8));
        let packed = i16::try_from(x + 8 * y).map_err(|_| Error::Field)?;
        if packed <= previous {
            return Err(Error::Field);
        }
        previous = packed;
        body.extend(packed.to_be_bytes());
        body.extend(object.index.to_be_bytes());
        // The Java name hash and i16 size precede the class-specific bytes.
        match state {
            LockState::Window(locked) => {
                body.extend([0x9a, 0x70, 0xc8, 0x10, 0, 1, u8::from(locked)]);
            }
            LockState::Door {
                open,
                locked,
                locked_by_key,
                key_id,
            } => {
                if key_id < -1 || (open && locked) || (locked_by_key && !locked) {
                    return Err(Error::Field);
                }
                body.extend([0, 0x20, 0x97, 0xce, 0, 7]);
                body.extend([open, locked, locked_by_key].map(u8::from));
                body.extend(key_id.to_be_bytes());
            }
        }
    }
    body.extend((-1_i16).to_be_bytes());
    Ok(body)
}

/// A checked client request borrowing its record list. See the [module example](crate::terrain).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request<'a>(
    /// Exact-length input validated by [Self::decode].
    Kind<'a>,
);

/// Fields remaining after the game header has been consumed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind<'a> {
    /// Full indoor region state, empty for an unmodified world.
    Regions,
    /// Numbered chunk records, exactly twenty bytes each.
    Chunks(
        /// Original network-order count and records.
        &'a [u8],
    ),
    /// Client finished loading the main player.
    Done,
}

/// Decoding and corresponding base-world replies.
impl<'a> Request<'a> {
    /// Checks one complete game `body` without allocating. See [crate::terrain].
    ///
    /// The local bound of 256 chunks permits coalesced requests while keeping
    /// the complete response under two large-MTU datagrams.
    ///
    /// # Errors
    ///
    /// Rejects truncated, oversized or unknown messages, invalid counts,
    /// negative request IDs and CRCs beyond the unsigned 32-bit range.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        Ok(Self(match body {
            [0x86, 0, 194] => Kind::Regions,
            [0x86, 0, 41, payload @ ..] => {
                let (count, records) = payload.split_first_chunk().ok_or(Error::Length)?;
                let n = usize::try_from(i32::from_be_bytes(*count)).map_err(|_| Error::Length)?;
                if !(1..=256).contains(&n) || records.len() != 20 * n {
                    return Err(Error::Length);
                }
                for rec in records.as_chunks::<20>().0 {
                    if !matches!(rec.first(), Some(0..=127)) || rec.get(12..16) != Some(&[0; 4]) {
                        return Err(Error::Field);
                    }
                }
                Kind::Chunks(payload)
            }
            [0x86, 0, 3, ms @ ..] if ms.len() == 8 && matches!(ms.first(), Some(0..=127)) => {
                Kind::Done
            }
            _ => return Err(Error::Message),
        }))
    }

    /// Returns whether this request requires an ordered completion reply. See [crate::terrain].
    pub fn done(&self) -> bool {
        matches!(self.0, Kind::Done)
    }

    /// Returns whether the request contains a chunk list. See [crate::terrain].
    pub fn chunks(&self) -> bool {
        matches!(self.0, Kind::Chunks(_))
    }

    /// Returns an owned reply or `None` for an empty indoor region set.
    ///
    /// A world without saved edits uses local base terrain and preserves
    /// the client's own cache. See the [module example](crate::terrain).
    pub fn reply(&self) -> Option<Vec<u8>> {
        match self.0 {
            Kind::Regions => None,
            Kind::Done => Some(vec![0x86, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0]),
            Kind::Chunks(payload) => {
                let (count, records) = payload.split_at_checked(4)?;
                let mut out = Vec::with_capacity(7 + records.len() / 4);
                out.extend([0x86, 0, 42]);
                out.extend(count);
                for rec in records.as_chunks::<20>().0 {
                    out.extend(rec.get(..4)?);
                    out.push(1);
                }
                Some(out)
            }
        }
    }
}
