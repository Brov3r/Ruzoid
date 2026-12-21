//! Game Login messages for the two direct Build 42.23.0 joins.
//!
//! Decode only complete, reassembled game envelopes. [Login] borrows private fields for authentication.
//! [ClientMessage] only validates the envelope. Neither establishes identity.
//! [Response] validates the fixed reference envelopes. Use [crate::world] to encode live worlds.
//!
//! # Examples
//!
//! ```
//! use protocol::login::{ClientMessage, Error, PlayerSlot, Response, DETAILS_SIZE, PART_SIZE};
//! let request = ClientMessage::decode(&[0x86, 0, 4, 0])?;
//! assert_eq!(request, ClientMessage::LoadPlayerProfile(PlayerSlot(0)));
//! let data = vec![0; DETAILS_SIZE];
//! let first = Response::Details { offset: 0, bytes: &data[..PART_SIZE] };
//! let packet = first.encode()?;
//! assert_eq!(packet.len(), 1041);
//! assert!(Response::decode(&packet)? == first);
//! # Ok::<(), Error>(())
//! ```

use thiserror::Error;

mod denial;
/// Server-to-client failure reasons for this build.
pub use denial::AccessDenied;

/// Game version accepted by the password admission path.
pub const VERSION: &str = "42.23.0";

/// Untrusted Login fields borrowed from one complete envelope.
///
/// No field is authenticated. The credential is a reusable secret. Do not log
/// the envelope or its fields.
///
/// # Examples
///
/// ```
/// use protocol::login::{Login, Error, VERSION};
/// let bytes=b"\x86\x00\x01\x00\x02QA\x00\x00\x00\x0742.23.0\x00\x00\x00\x01";
/// let login=Login::decode(bytes)?;
/// assert_eq!(login.version,VERSION);
/// assert!(login.credential.is_empty());
/// # Ok::<(),Error>(())
/// ```
#[derive(PartialEq, Eq)]
pub struct Login<'a> {
    /// Trimmed account name, subject to server policy.
    pub username: &'a str,
    /// Trimmed password equivalent, possibly absent or malformed.
    pub credential: &'a str,
    /// Trimmed version supplied by the client.
    pub version: &'a str,
    /// Authentication method number, including unsupported values.
    pub method: i32,
}

/// Structural parsing is separate from application denials.
impl<'a> Login<'a> {
    /// Reads all fields of `body` without allocating or retaining ownership.
    ///
    /// The caller checks the method, version and credentials before granting access.
    ///
    /// # Errors
    ///
    /// Rejects a wrong ordinal, invalid string framing, malformed UTF-8 or extra bytes.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let mut fields = body.strip_prefix(&[0x86, 0, 1]).ok_or(Error::Message)?;
        let value = Self {
            username: string(&mut fields)?,
            credential: string(&mut fields)?,
            version: string(&mut fields)?,
            method: i32::from_be_bytes(take(&mut fields)?),
        };
        if !fields.is_empty() {
            return Err(Error::Length);
        }
        Ok(value)
    }
}

/// Table lengths excluding the seven-byte region header, in one-based region order.
pub const REGION_SIZES: [usize; 4] = [16771, 16711, 16707, 16771];
/// Reassembled ConnectionDetails byte count for the two captured world snapshots.
pub const DETAILS_SIZE: usize = 133393;
/// Full-size part payload in bytes before adding the 17-byte game header.
pub const PART_SIZE: usize = 1024;

/// Prefix shared by server parts and the short client message.
const DETAILS: [u8; 5] = [0x86, 0, 0x2b, 3, 0];
/// Game prefix for one reassembled SpawnRegion.
const REGION: [u8; 3] = [0x86, 0, 0x75];

/// Reason a game message is outside the [supported exchange](crate::login).
/// No strings, identifiers or body bytes are retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum Error {
    /// Unknown game prefix, direction or message kind.
    #[error("unsupported Login exchange message")]
    Message,
    /// Missing bytes, negative string count or trailing bytes.
    #[error("invalid Login exchange length")]
    Length,
    /// A string is not UTF-8 or fails the decoder's field checks.
    #[error("invalid Login string field")]
    Field,
    /// Client supplied a different build.
    #[error("unsupported client build")]
    Version,
    /// Authentication type outside the no-Steam samples.
    #[error("unsupported authentication type")]
    AuthType,
    /// Unobserved player slot, region index or table length.
    #[error("unsupported player slot or spawn region")]
    Index,
    /// Part offset, length or total disagrees with the captured world shape.
    #[error("invalid ConnectionDetails part")]
    Part,
}

/// Zero-based local player index in a [`ClientMessage::LoadPlayerProfile`] request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerSlot(
    /// Only zero and one were observed.
    pub u8,
);

/// One-based identifier of a [`Response::Region`], checked on encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionId(
    /// Wire value in the captured range 1 through 4.
    pub u32,
);

/// Client events through queue admission. See the [profile example](crate::profile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientMessage {
    /// Well-formed Login request. The credential has not been verified.
    Login,
    /// Five-byte client RequestData message observed after ConnectionDetails.
    DetailsSignal,
    /// Profile lookup, with no character data.
    LoadPlayerProfile(
        /// Slot supplied in the request.
        PlayerSlot,
    ),
    /// Start loading queue admission after the first absent slot.
    LoginQueueRequest,
    /// First observed RequestData after immediate admission.
    OutfitRequest,
}

/// Advances `input` by one fixed-width field and returns its bytes.
///
/// # Errors
///
/// Leaves the cursor unchanged when fewer than `N` bytes remain.
pub(super) fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], Error> {
    let (value, tail) = input.split_first_chunk().ok_or(Error::Length)?;
    *input = tail;
    Ok(*value)
}

/// Reads a signed-length UTF-8 field from `input` and trims through U+0020.
/// The result borrows the original bytes.
///
/// # Errors
///
/// Rejects a negative length, incomplete data or invalid UTF-8. Discard the
/// cursor on failure because the length prefix may already have been read.
fn string<'a>(input: &mut &'a [u8]) -> Result<&'a str, Error> {
    let length = usize::try_from(i16::from_be_bytes(take(input)?)).map_err(|_| Error::Length)?;
    let (bytes, rest) = input.split_at_checked(length).ok_or(Error::Length)?;
    let value = str::from_utf8(bytes).map_err(|_| Error::Field)?;
    *input = rest;
    Ok(value.trim_matches(|c: char| c <= ' '))
}

/// Stateless validation of messages received by the game server.
impl ClientMessage {
    /// Borrows the trimmed user name from a complete, validated Login `body`.
    ///
    /// Never log the name. A match does not establish a user's identity.
    ///
    /// # Errors
    ///
    /// Rejects non-Login messages or any failure from [`Self::decode`].
    pub fn login_name(body: &[u8]) -> Result<&str, Error> {
        if Self::decode(body)? != Self::Login {
            return Err(Error::Message);
        }
        let mut fields = body.get(3..).ok_or(Error::Length)?;
        string(&mut fields)
    }

    /// Validates one `body` and returns its event without copying account data.
    /// See the [module example](crate::login).
    ///
    /// # Errors
    ///
    /// Rejects unsupported IDs, wrong lengths, malformed text, an empty user,
    /// credentials outside the observed 60-byte form, a different build or
    /// auth type, and profile slots beyond one.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        match body {
            [0x86, 0, 1, ..] => {
                let login = Login::decode(body)?;
                if login.username.is_empty() || login.credential.len() != 60 {
                    return Err(Error::Field);
                }
                if login.version != VERSION {
                    return Err(Error::Version);
                }
                if login.method != 1 {
                    return Err(Error::AuthType);
                }
                Ok(Self::Login)
            }
            bytes if bytes == DETAILS => Ok(Self::DetailsSignal),
            [0x86, 0, 2] => Ok(Self::LoginQueueRequest),
            [0x86, 0, 0x2b, 1, 1] => Ok(Self::OutfitRequest),
            [0x86, 0, 4, slot] if *slot <= 1 => Ok(Self::LoadPlayerProfile(PlayerSlot(*slot))),
            [0x86, 0, 4, _] => Err(Error::Index),
            _ => Err(Error::Message),
        }
    }
}

/// Server message borrowing a region table or a slice of the ConnectionDetails
/// block. The [module example](crate::login) shows a full-size part.
#[derive(PartialEq, Eq)]
pub enum Response<'a> {
    /// One complete region before RakNet fragmentation.
    Region {
        /// Position in the world's four-region list.
        id: RegionId,
        /// Serialized table without the game header.
        table: &'a [u8],
    },
    /// A single independently transmitted ConnectionDetails part.
    Details {
        /// Byte position from the start of the world block.
        offset: usize,
        /// Exactly the remaining bytes up to [`PART_SIZE`].
        bytes: &'a [u8],
    },
}

/// Symmetric framing with a fixed, bounded world profile.
impl<'a> Response<'a> {
    /// Checks the region table length or aligned part boundaries.
    ///
    /// # Errors
    ///
    /// Rejects unsupported indices, lengths and offsets before allocation.
    fn validate(&self) -> Result<(), Error> {
        match self {
            Self::Region { id, table } => {
                let index = usize::try_from(id.0)
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .ok_or(Error::Index)?;
                if REGION_SIZES.get(index) != Some(&table.len()) {
                    return Err(Error::Index);
                }
            }
            Self::Details { offset, bytes } => {
                if *offset >= DETAILS_SIZE
                    || !offset.is_multiple_of(PART_SIZE)
                    || bytes.len() != PART_SIZE.min(DETAILS_SIZE - *offset)
                {
                    return Err(Error::Part);
                }
            }
        }
        Ok(())
    }

    /// Reads a complete server `body` and borrows only its payload.
    /// See the [module example](crate::login).
    ///
    /// # Errors
    ///
    /// Rejects unknown headers, incomplete words, inconsistent sizes,
    /// invalid indices or parts outside the observed block.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let message = if let Some(mut input) = body.strip_prefix(&REGION) {
            Self::Region {
                id: RegionId(u32::from_be_bytes(take(&mut input)?)),
                table: input,
            }
        } else if let Some(mut input) = body.strip_prefix(&DETAILS) {
            let mut word =
                || usize::try_from(u32::from_be_bytes(take(&mut input)?)).map_err(|_| Error::Part);
            let total = word()?;
            let offset = word()?;
            let size = word()?;
            if total != DETAILS_SIZE || size != input.len() {
                return Err(Error::Part);
            }
            Self::Details {
                offset,
                bytes: input,
            }
        } else {
            return Err(Error::Message);
        };
        message.validate()?;
        Ok(message)
    }

    /// Returns one validated game envelope ready for reliable unordered delivery.
    /// See the [module example](crate::login).
    ///
    /// # Errors
    ///
    /// Rejects invalid region IDs, wrong table sizes, unaligned offsets,
    /// incorrect part lengths or fields that cannot fit a 32-bit word.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let mut out = Vec::new();
        match self {
            Self::Region { id, table } => {
                out.extend(REGION);
                out.extend(id.0.to_be_bytes());
                out.extend_from_slice(table);
            }
            Self::Details { offset, bytes } => {
                out.extend(DETAILS);
                for n in [DETAILS_SIZE, *offset, bytes.len()] {
                    out.extend(u32::try_from(n).map_err(|_| Error::Part)?.to_be_bytes());
                }
                out.extend_from_slice(bytes);
            }
        }
        Ok(out)
    }
}
