//! Map loading, map markers, environmental sounds and server notifications.
//!
//! Each codec accepts a complete game envelope after transport reassembly.
//! A parsed client request does not confer authority over any part of the world.
//!
//! # Examples
//!
//! ```
//! use protocol::environment::{ChunkObjectStateRequest, Error, SyncPuddles};
//! let request = ChunkObjectStateRequest { chunks: vec![[150, 425], [151, 425]] };
//! let bytes = request.encode()?;
//! assert_eq!(ChunkObjectStateRequest::decode(&bytes)?, request);
//! let dry = SyncPuddles.encode();
//! assert_eq!(SyncPuddles::decode(&dry)?, SyncPuddles);
//! # Ok::<(), Error>(())
//! ```
mod map;
mod sound;

use crate::{connected::OnlineId, create::Reader, login::take};

/// Shared game envelope errors. See the [module example](crate::environment).
pub use crate::login::Error;
/// Primary-slot map loading and single-player markers. See [`MapMarker`].
pub use map::{MapMarker, MapRequest, MarkerDetails, ServerMap};
/// Standalone playback and world noise reports. See [`WorldSoundPacket`].
pub use sound::{PlayWorldSound, Shout, SoundSource, WorldSoundPacket};

/// Checks the common field invariant `valid`.
///
/// # Errors
///
/// Returns a field error when the supplied condition is false.
fn check(valid: bool) -> Result<(), Error> {
    if valid { Ok(()) } else { Err(Error::Field) }
}

/// Returns the fields following the complete game prefix and packet `id` in `body`.
///
/// # Errors
///
/// Rejects a missing or incorrect game header.
fn fields(body: &[u8], id: u8) -> Result<Reader<'_>, Error> {
    match body {
        [0x86, 0, code, rest @ ..] if *code == id => Ok(Reader(rest)),
        _ => Err(Error::Message),
    }
}

/// Checks that `input` is exhausted after reading a complete message.
///
/// # Errors
///
/// Fails on any trailing bytes.
fn finish(input: Reader<'_>) -> Result<(), Error> {
    if input.0.is_empty() {
        Ok(())
    } else {
        Err(Error::Length)
    }
}

/// Reads one canonical boolean from `input`, advancing past it.
///
/// # Errors
///
/// Rejects an absent byte or values above one.
fn flag(input: &mut Reader<'_>) -> Result<bool, Error> {
    match take(&mut input.0)? {
        [0] => Ok(false),
        [1] => Ok(true),
        _ => Err(Error::Field),
    }
}

/// Returns the validated online identity from the signed wire value `id`.
///
/// # Errors
///
/// Rejects an identity outside Build 42's 1024 online player slots.
fn online(id: i16) -> Result<OnlineId, Error> {
    check((0..1024).contains(&id))?;
    Ok(OnlineId(id))
}

/// Checks horizontal world coordinates `x` and `y` in fractional tiles.
///
/// # Errors
///
/// Rejects nonfinite, negative and out-of-world coordinates.
fn horizontal([x, y]: [f32; 2]) -> Result<(), Error> {
    check((0.0..65536.0).contains(&x) && (0.0..65536.0).contains(&y))
}

/// Dry ground, zero puddle size and zero muddy puddles. See [crate::environment].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncPuddles;

/// The observed dry server update for game ID 192.
impl SyncPuddles {
    /// Returns the server envelope with three positive zero floats. See [crate::environment].
    pub fn encode(self) -> [u8; 15] {
        [0x86, 0, 192, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    }

    /// Checks the complete dry update in `body`. See [crate::environment].
    ///
    /// # Errors
    ///
    /// Rejects other messages, incorrect lengths and unobserved float representations.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let payload = fields(body, 192)?;
        if payload.0.len() != 12 {
            return Err(Error::Length);
        }
        check(payload.0 == [0; 12])?;
        Ok(Self)
    }
}

/// Client query for object changes in loaded chunks. See [crate::environment].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChunkObjectStateRequest {
    /// One to 225 X/Y chunk pairs in request order, each coordinate in `0..8192`.
    pub chunks: Vec<[i16; 2]>,
}

/// Validates both coordinates of `chunk` in the supported world.
///
/// # Errors
///
/// Rejects negative or out-of-world chunk indices.
fn check_chunk(chunk: [i16; 2]) -> Result<(), Error> {
    check(
        chunk
            .into_iter()
            .all(|coordinate| (0..8192).contains(&coordinate)),
    )
}

/// Queries in game ID 216 count individual shorts, two per chunk.
impl ChunkObjectStateRequest {
    /// Decodes `body` into an owned list after validating the byte count. See [crate::environment].
    ///
    /// # Errors
    ///
    /// Rejects the wrong header, empty, odd, excessive or inconsistent counts,
    /// truncated or trailing bytes and invalid chunk coordinates.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut input = fields(body, 216)?;
        let count = usize::try_from(input.int()?).map_err(|_| Error::Length)?;
        if !(2..=450).contains(&count) || !count.is_multiple_of(2) || input.0.len() != 2 * count {
            return Err(Error::Length);
        }
        let mut chunks = Vec::with_capacity(count / 2);
        for &[a, b, c, d] in input.0.as_chunks::<4>().0 {
            let pair = [i16::from_be_bytes([a, b]), i16::from_be_bytes([c, d])];
            check_chunk(pair)?;
            chunks.push(pair);
        }
        let request = Self { chunks };
        request.check_window()?;
        Ok(request)
    }

    /// Bounds the extended entry grid while preserving small incremental batches.
    ///
    /// # Errors
    ///
    /// Rejects empty or oversized lists. Above the original 13-wide limit
    /// only distinct addresses from one 15-wide view can consume the extra budget.
    fn check_window(&self) -> Result<(), Error> {
        match self.chunks.len() {
            1..=169 => return Ok(()),
            170..=225 => {}
            _ => return Err(Error::Length),
        }
        let left = self
            .chunks
            .iter()
            .map(|p| p[0])
            .min()
            .ok_or(Error::Length)?;
        let top = self
            .chunks
            .iter()
            .map(|p| p[1])
            .min()
            .ok_or(Error::Length)?;
        let mut rows = [0u16; 15];
        for &[x, y] in &self.chunks {
            let dx = x.abs_diff(left);
            let row = rows
                .get_mut(usize::from(y.abs_diff(top)))
                .ok_or(Error::Length)?;
            if dx >= 15 || *row & (1 << dx) != 0 {
                return Err(Error::Length);
            }
            *row |= 1 << dx;
        }
        Ok(())
    }

    /// Builds a client envelope preserving the requested order. See [crate::environment].
    ///
    /// # Errors
    ///
    /// Rejects invalid view sizes, repeated or distant chunks in an extended
    /// window and out-of-world coordinates.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.check_window()?;
        let count = i32::try_from(self.chunks.len() * 2).map_err(|_| Error::Length)?;
        let mut body = Vec::with_capacity(7 + self.chunks.len() * 4);
        body.extend([0x86, 0, 216]);
        body.extend(count.to_be_bytes());
        for &pair in &self.chunks {
            check_chunk(pair)?;
            for coordinate in pair {
                body.extend(coordinate.to_be_bytes());
            }
        }
        Ok(body)
    }
}

/// Server-authorized destination for one player.
///
/// # Examples
///
/// ```
/// use protocol::{connected::OnlineId, environment::{Error, Teleport}};
/// let update = Teleport { player: OnlineId(4), position: [1200.5, 3400.25, -1.0] };
/// assert_eq!(Teleport::decode(&update.encode()?)?, update);
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teleport {
    /// Intended online player in the range 0 through 1023.
    pub player: OnlineId,
    /// Fractional X, Y and Z in tiles, with Z between −32 and 31 inclusive.
    pub position: [f32; 3],
}

/// Server-to-client notification in game ID 223.
impl Teleport {
    /// Decodes one server `body` without authorizing the move. See [`Teleport`].
    ///
    /// # Errors
    ///
    /// Rejects other messages, truncated or trailing fields, invalid identities
    /// and nonfinite or out-of-world destinations.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut input = fields(body, 223)?;
        let player = online(i16::from_be_bytes(take(&mut input.0)?))?;
        let x = f32::from_be_bytes(take(&mut input.0)?);
        let y = f32::from_be_bytes(take(&mut input.0)?);
        horizontal([x, y])?;
        let z = input.number(-32.0, 31.0)?;
        finish(input)?;
        Ok(Self {
            player,
            position: [x, y, z],
        })
    }

    /// Builds one server notification with fractional tile coordinates. See [`Teleport`].
    ///
    /// # Errors
    ///
    /// Rejects an invalid online ID or a nonfinite or out-of-world destination.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        let [x, y, z] = self.position;
        horizontal([x, y])?;
        check((-32.0..=31.0).contains(&z))?;
        let mut body = vec![0x86, 0, 223];
        body.extend(online(self.player.0)?.0.to_be_bytes());
        for coordinate in self.position {
            body.extend(coordinate.to_be_bytes());
        }
        Ok(body)
    }
}
