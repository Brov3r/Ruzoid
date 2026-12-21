//! Profile responses and immediate admission for the observed no-Steam joins.
//!
//! The input to [`Reply::decode`] is a complete game envelope. The corresponding
//! requests use [`crate::login::ClientMessage`]. No character data is logged.
//!
//! # Examples
//!
//! ```
//! use protocol::{login::{ClientMessage, Error, PlayerSlot}, profile::Reply};
//! let slot=PlayerSlot(0);
//! assert_eq!(ClientMessage::decode(&[134,0,4,0])?, ClientMessage::LoadPlayerProfile(slot));
//! assert_eq!(Reply::Absent(slot).encode()?, [134,0,4,0,0]);
//! assert!(Reply::decode(&[134,0,2,1])? == Reply::Immediate);
//! # Ok::<(), Error>(())
//! ```

use crate::login::{Error, PlayerSlot, take};

/// Largest initial player fitting 64 fragments at the smallest supported MTU.
const CHARACTER_BYTES: usize = 32768;
/// World serialization version in B238–240.
const VERSION: i32 = 253;

/// One ordered server message on channel zero. See the [module example](crate::profile).
///
/// A present response borrows private fields for `'a` and deliberately omits
/// debug formatting. Only a living primary character was observed.
#[derive(PartialEq)]
pub enum Reply<'a> {
    /// Terminal empty slot of a profile scan.
    Absent(
        /// Echo of the queried slot, either zero or one.
        PlayerSlot,
    ),
    /// Living slot-zero character using world version 253.
    Present {
        /// Finite X, Y and Z coordinates in wire order.
        position: [f32; 3],
        /// Unmodified private UTF-8 player name.
        name: &'a str,
        /// Opaque serialized character, without its length word.
        character: &'a [u8],
    },
    /// Permission to leave the loading queue immediately.
    Immediate,
}

/// Bidirectional codecs for the captured response profiles.
impl<'a> Reply<'a> {
    /// Checks the supported slot, name, character length and coordinate domain.
    ///
    /// # Errors
    ///
    /// Rejects unsupported values before encoding or exposing a borrowed reply.
    fn validate(&self) -> Result<(), Error> {
        match self {
            Self::Absent(PlayerSlot(0 | 1)) | Self::Immediate => Ok(()),
            Self::Absent(_) => Err(Error::Index),
            Self::Present {
                position,
                name,
                character,
            } => {
                if name.is_empty()
                    || i16::try_from(name.len()).is_err()
                    || !position.iter().all(|n| n.is_finite())
                {
                    return Err(Error::Field);
                }
                if !(1..=CHARACTER_BYTES).contains(&character.len()) {
                    return Err(Error::Length);
                }
                Ok(())
            }
        }
    }

    /// Reads one complete `body` and borrows any private name and character.
    /// See the [module example](crate::profile).
    ///
    /// # Errors
    ///
    /// Rejects unknown IDs, flags, slots, versions, non-finite positions,
    /// invalid UTF-8 and any incomplete, excessive or inconsistent length.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let reply = match body {
            [0x86, 0, 2, 1] => Self::Immediate,
            [0x86, 0, 4, 0, slot] => Self::Absent(PlayerSlot(*slot)),
            [0x86, 0, 4, 1, 0, tail @ ..] => {
                let mut input = tail;
                let position = [
                    f32::from_be_bytes(take(&mut input)?),
                    f32::from_be_bytes(take(&mut input)?),
                    f32::from_be_bytes(take(&mut input)?),
                ];
                if i32::from_be_bytes(take(&mut input)?) != VERSION {
                    return Err(Error::Version);
                }
                if take(&mut input)? != [0] {
                    return Err(Error::Field);
                }
                let len = usize::try_from(i16::from_be_bytes(take(&mut input)?))
                    .map_err(|_| Error::Length)?;
                let (name, mut rest) = input.split_at_checked(len).ok_or(Error::Length)?;
                let name = str::from_utf8(name).map_err(|_| Error::Field)?;
                let size = usize::try_from(i32::from_be_bytes(take(&mut rest)?))
                    .map_err(|_| Error::Length)?;
                if rest.len() != size {
                    return Err(Error::Length);
                }
                Self::Present {
                    position,
                    name,
                    character: rest,
                }
            }
            _ => return Err(Error::Message),
        };
        reply.validate()?;
        Ok(reply)
    }

    /// Returns a game envelope for reliable ordered delivery, before RakNet
    /// fragmentation. See the [module example](crate::profile).
    ///
    /// # Errors
    ///
    /// Rejects unsupported slots, invalid coordinates, empty or oversized
    /// names and character sizes beyond the transport budget.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        match self {
            Self::Immediate => Ok(vec![0x86, 0, 2, 1]),
            Self::Absent(slot) => Ok(vec![0x86, 0, 4, 0, slot.0]),
            Self::Present {
                position,
                name,
                character,
            } => {
                let mut out = vec![0x86, 0, 4, 1, 0];
                for coord in position {
                    out.extend(coord.to_be_bytes());
                }
                out.extend(VERSION.to_be_bytes());
                out.push(0);
                out.extend(
                    i16::try_from(name.len())
                        .map_err(|_| Error::Length)?
                        .to_be_bytes(),
                );
                out.extend_from_slice(name.as_bytes());
                out.extend(
                    i32::try_from(character.len())
                        .map_err(|_| Error::Length)?
                        .to_be_bytes(),
                );
                out.extend_from_slice(character);
                Ok(out)
            }
        }
    }
}
