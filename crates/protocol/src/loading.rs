//! RequestData resources and service requests during game loading.
//!
//! Decode only complete game messages. The session owner checks the order
//! and sends each reply as reliable unordered RakNet data. The same prepared
//! resources serve every authenticated peer in a vanilla world.
//!
//! # Examples
//!
//! ```
//! use protocol::loading::{Resource, Resources};
//! let resources = Resources::new(27, &[])?;
//! let first = Resource::decode(&[0x86, 0, 0x2b, 1, 1])?;
//! assert_eq!(resources.replies(first).len(), 4);
//! assert_eq!(first.next(), Some(Resource::PlayerZombies));
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::login::{Error, PART_SIZE};

/// Number of persistent outfit variants in the vanilla build.
const VARIANTS: u16 = 500;
/// Number of recorded media IDs in the unmodified client.
const MEDIA_COUNT: usize = 352;
/// Length in bytes of a hyphenated ASCII media UUID.
const UUID_BYTES: usize = 36;

/// RequestData resource during game loading. See the [module example](crate::loading).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Resource {
    /// Seeds for persistent zombie outfit variants.
    Outfits = 1,
    /// Reanimated player descriptors, empty for a new world.
    PlayerZombies = 2,
    /// Recorded media IDs in index order.
    Radio = 3,
    /// Shared map symbols, empty for a new world.
    Map = 4,
    /// Player exploration data, requested separately after Checksum.
    Visited = 5,
}

/// Typed requests independent of session state.
impl Resource {
    /// Reads an exact client RequestData `body`. See the [module example](crate::loading).
    ///
    /// # Errors
    ///
    /// Rejects missing or extra bytes, unknown IDs, other message types
    /// and requests outside the supported resource set.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        match body {
            [0x86, 0, 0x2b, 1, 1] => Ok(Self::Outfits),
            [0x86, 0, 0x2b, 1, 2] => Ok(Self::PlayerZombies),
            [0x86, 0, 0x2b, 1, 3] => Ok(Self::Radio),
            [0x86, 0, 0x2b, 1, 4] => Ok(Self::Map),
            [0x86, 0, 0x2b, 1, 5] => Ok(Self::Visited),
            _ => Err(Error::Message),
        }
    }

    /// Returns the next request in the initial chain, or `None` for either map.
    ///
    /// See the [module example](crate::loading).
    pub fn next(self) -> Option<Self> {
        match self {
            Self::Outfits => Some(Self::PlayerZombies),
            Self::PlayerZombies => Some(Self::Radio),
            Self::Radio => Some(Self::Map),
            Self::Map | Self::Visited => None,
        }
    }

    /// Frames `payload` as one full message or a sequence of 1024-byte parts.
    ///
    /// # Errors
    ///
    /// Rejects lengths or offsets outside the signed 32-bit wire range.
    fn frame(self, payload: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
        let multipart = payload.len() >= PART_SIZE;
        let kind = if multipart { 3 } else { 2 };
        let mut packets = Vec::with_capacity(payload.len().div_ceil(PART_SIZE));
        for (index, chunk) in payload.chunks(PART_SIZE).enumerate() {
            let mut packet = Vec::with_capacity(chunk.len() + if multipart { 17 } else { 5 });
            packet.extend([0x86, 0, 0x2b, kind, self as u8]);
            if multipart {
                for value in [payload.len(), index * PART_SIZE, chunk.len()] {
                    packet.extend(
                        i32::try_from(value)
                            .map_err(|_| Error::Length)?
                            .to_be_bytes(),
                    );
                }
            }
            packet.extend(chunk);
            packets.push(packet);
        }
        Ok(packets)
    }
}

/// Prepared RequestData replies for a single world. See the [module example](crate::loading).
pub struct Resources {
    /// Outfit parts in byte-offset order.
    outfits: Vec<Vec<u8>>,
    /// Empty reanimated player list.
    zombies: Vec<Vec<u8>>,
    /// FullData with count zero or the ordered parts of the vanilla media list.
    radio: Vec<Vec<u8>>,
    /// Empty font and shared symbol tables.
    map: Vec<Vec<u8>>,
    /// Missing exploration data represented by two zero lengths.
    visited: Vec<Vec<u8>>,
}

/// Initial resource generation and allocation-free lookup.
impl Resources {
    /// Builds all replies from a persistent world `seed` and sorted `media` IDs.
    ///
    /// An empty slice declares no registered recordings. A populated list
    /// must contain all 352 vanilla IDs. See the [module example](crate::loading).
    ///
    /// # Errors
    ///
    /// Rejects a partial, excessive, unordered or malformed media list
    /// and any unrepresentable wire length.
    pub fn new(seed: u64, media: &[String]) -> Result<Self, Error> {
        let index = radio_index(media)?;
        Ok(Self {
            outfits: Resource::Outfits.frame(&outfit_variants(seed))?,
            zombies: Resource::PlayerZombies.frame(&0i16.to_be_bytes())?,
            radio: Resource::Radio.frame(&index)?,
            map: Resource::Map.frame(&[0; 5])?,
            visited: Resource::Visited.frame(&[0; 8])?,
        })
    }

    /// Borrows all game messages for `resource` in ascending byte-offset order.
    ///
    /// Each body can be passed directly to the reliable unordered sender.
    /// See the [module example](crate::loading).
    pub fn replies(&self, resource: Resource) -> &[Vec<u8>] {
        match resource {
            Resource::Outfits => &self.outfits,
            Resource::PlayerZombies => &self.zombies,
            Resource::Radio => &self.radio,
            Resource::Map => &self.map,
            Resource::Visited => &self.visited,
        }
    }
}

/// Post-checksum service query with an empty client body.
///
/// # Examples
///
/// ```
/// use protocol::loading::Service;
/// let request = Service::decode(&[0x86, 1, 0x26])?;
/// let reply = request.reply(96400, 101)?;
/// assert_eq!(&reply[..3], &[0x86, 1, 0x26]);
/// # Ok::<(), protocol::login::Error>(())
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Service {
    /// Broadcast station names, distinct from [Resource::Radio].
    Radio,
    /// Fish and trash seeds without active points.
    Fishing,
}

/// Exact request recognition and initial service responses.
impl Service {
    /// Decodes a complete game `body`. See the [service example](Service).
    ///
    /// # Errors
    ///
    /// Rejects missing or extra bytes and unrelated message IDs.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        match body {
            [0x86, 1, 0x26] => Ok(Self::Radio),
            [0x86, 0, 0xda] => Ok(Self::Fishing),
            _ => Err(Error::Message),
        }
    }

    /// Returns one complete game message. See the [service example](Service).
    ///
    /// Radio uses the emergency `frequency` in kHz from ConnectionDetails.
    /// Fishing derives stable seeds from `reset_id` and starts with no
    /// disabled fishing points or chum locations.
    ///
    /// # Errors
    ///
    /// Rejects radio frequencies outside the vanilla tuning grid and
    /// fishing reset IDs outside the world's supported range.
    pub fn reply(self, frequency: u32, reset_id: i32) -> Result<Vec<u8>, Error> {
        match self {
            Self::Radio => {
                if !(88000..108000).contains(&frequency) || !frequency.is_multiple_of(200) {
                    return Err(Error::Field);
                }
                let mut packet = vec![0x86, 1, 0x26];
                packet.extend(1i32.to_be_bytes());
                packet.extend(b"\x00\x09Emergency");
                packet.extend(1i32.to_be_bytes());
                packet.extend(frequency.to_be_bytes());
                packet.extend(b"\x00\x24Automated Emergency Broadcast System");
                packet.push(0);
                Ok(packet)
            }
            Self::Fishing => {
                if !(0..100_000_000).contains(&reset_id) {
                    return Err(Error::Field);
                }
                let mut packet = vec![0x86, 0, 0xda];
                let seed = reset_id.unsigned_abs();
                for value in [seed % 100_000, seed.rotate_left(13) % 100_000, 0, 0] {
                    packet.extend(value.to_be_bytes());
                }
                Ok(packet)
            }
        }
    }
}

/// Derives persistent nonnegative outfit seeds from the world's `seed`.
///
/// The high bits of a fixed 64-bit linear congruential sequence keep
/// appearance choices deterministic across restarts and Rust upgrades.
fn outfit_variants(mut seed: u64) -> Vec<u8> {
    let mut payload = Vec::with_capacity(10 + usize::from(VARIANTS) * 8);
    payload.extend(b"PSTZ");
    payload.extend(1i32.to_be_bytes());
    payload.extend(VARIANTS.to_be_bytes());
    for _ in 0..VARIANTS {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let variant = (seed >> 33) % 2147483647;
        payload.extend(variant.to_be_bytes());
    }
    payload
}

/// Returns whether `id` is a lowercase hyphenated UUID as used by recorded media.
fn valid_media_id(id: &str) -> bool {
    id.len() == UUID_BYTES
        && id.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
        })
}

/// Encodes the sorted `media` registry as a count followed by UTF strings.
///
/// # Errors
///
/// Rejects the wrong number of IDs, duplicates, invalid UUID text, an
/// unsorted index or lengths that exceed the wire range.
fn radio_index(media: &[String]) -> Result<Vec<u8>, Error> {
    if !media.is_empty() && media.len() != MEDIA_COUNT {
        return Err(Error::Length);
    }
    let mut payload = Vec::with_capacity(4 + media.len() * (2 + UUID_BYTES));
    payload.extend(
        i32::try_from(media.len())
            .map_err(|_| Error::Length)?
            .to_be_bytes(),
    );
    let mut previous = "";
    for id in media {
        if !valid_media_id(id) || id.as_str() <= previous {
            return Err(Error::Field);
        }
        previous = id;
        payload.extend(
            i16::try_from(id.len())
                .map_err(|_| Error::Length)?
                .to_be_bytes(),
        );
        payload.extend(id.as_bytes());
    }
    Ok(payload)
}
