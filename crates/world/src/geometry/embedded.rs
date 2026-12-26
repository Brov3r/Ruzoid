//! Process-wide, immutable geometry published only after both checks succeed.

use super::packed::{Layout, STRUCTURES, TERRAIN};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read, Write},
    sync::OnceLock,
};

/// One complete pair of random-access directories for this map version.
pub(super) struct Directories {
    /// Terrain flags for movement, access and vehicle queries.
    pub(super) terrain: Box<[u8]>,
    /// Original slot counts and independent wall ownership.
    pub(super) structures: Box<[u8]>,
}

/// Restores `stream` and attaches the input name from `layout` to any error.
///
/// # Errors
///
/// Returns the underlying format, checksum or length failure with its index name.
fn open(layout: Layout, stream: &[u8]) -> io::Result<Box<[u8]>> {
    layout
        .decode(stream)
        .map_err(|error| io::Error::new(error.kind(), format!("{} index: {error}", layout.name)))
}

/// Published only once. A rejected cache never occupies the cell.
static MAP: OnceLock<io::Result<Directories>> = OnceLock::new();

/// Opens the embedded streams if no verified cache was supplied before first use.
///
/// Drop the first decoder before opening the second. Preserve a decoding
/// failure so direct lookups never retry decompression during simulation.
#[inline]
fn map() -> &'static io::Result<Directories> {
    MAP.get_or_init(|| {
        Ok(Directories {
            terrain: open(
                TERRAIN,
                include_bytes!(concat!(env!("OUT_DIR"), "/terrain.xz")),
            )?,
            structures: open(
                STRUCTURES,
                include_bytes!(concat!(env!("OUT_DIR"), "/structures.xz")),
            )?,
        })
    })
}

/// Reads one exact-size directory from `input` using the compiled `layout`.
///
/// # Errors
///
/// Propagates read failures and rejects any mismatch with the `digest`
/// generated from the scanner output when building this executable.
fn read_index(input: &mut impl Read, layout: Layout, digest: &[u8; 32]) -> io::Result<Box<[u8]>> {
    let mut bytes = vec![0; layout.size].into_boxed_slice();
    input.read_exact(&mut bytes)?;
    if <[u8; 32]>::from(Sha256::digest(&bytes)) != *digest {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} cache mismatch", layout.name),
        ));
    }
    Ok(bytes)
}

/// Validates the complete cache from `input` and publishes both directories together.
///
/// Call before [crate::storage::prepare] or any map lookups. A previously
/// initialized map stays in place. The cache supplies no trusted metadata.
/// Its contents must match the two build-time SHA-256 digests in this binary.
///
/// # Errors
///
/// Returns read errors, a length or digest mismatch, or an earlier embedded
/// initialization error. Invalid input leaves the embedded fallback available.
///
/// # Examples
///
/// See [write_cache] for an in-memory round trip.
pub fn load_cache(mut input: impl Read) -> io::Result<()> {
    let terrain = read_index(
        &mut input,
        TERRAIN,
        include_bytes!(concat!(env!("OUT_DIR"), "/terrain.sha256")),
    )?;
    let structures = read_index(
        &mut input,
        STRUCTURES,
        include_bytes!(concat!(env!("OUT_DIR"), "/structures.sha256")),
    )?;
    if input.read(&mut [0])? != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "trailing map cache bytes",
        ));
    }
    if MAP
        .set(Ok(Directories {
            terrain,
            structures,
        }))
        .is_err()
    {
        // A direct lookup already initialized the map. Preserve its result.
        return prepare();
    }
    Ok(())
}

/// Writes the exact terrain and structure bytes, in that order, to `output`.
///
/// Opens the embedded map on first access. The caller owns flushing and
/// publication. Use a temporary file until both writes have succeeded.
///
/// # Errors
///
/// Returns initialization or output errors. The output may be incomplete.
///
/// # Examples
///
/// ```
/// let mut image = Vec::new();
/// world::geometry::write_cache(&mut image)?;
/// world::geometry::load_cache(image.as_slice())?;
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn write_cache(mut output: impl Write) -> io::Result<()> {
    let data = validated()?;
    output.write_all(&data.terrain)?;
    output.write_all(&data.structures)
}

/// Returns the shared pair with a diagnostic on failure.
///
/// # Errors
///
/// Preserves the original error kind and the failing directory's name.
fn validated() -> io::Result<&'static Directories> {
    map()
        .as_ref()
        .map_err(|error| io::Error::new(error.kind(), error.to_string()))
}

/// Publishes both validated directories for all subsequent lookups.
///
/// # Errors
///
/// Propagates failure of either stream. A failed initialization stays failed.
pub(crate) fn prepare() -> io::Result<()> {
    validated().map(|_| ())
}

/// Borrows the shared map, or nothing after a startup error.
#[inline]
pub(super) fn directories() -> Option<&'static Directories> {
    map().as_ref().ok()
}

#[cfg(test)]
#[path = "../../tests/unit/geometry/embedded.rs"]
mod tests;
