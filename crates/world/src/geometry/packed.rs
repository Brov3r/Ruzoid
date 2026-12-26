//! Shared build and startup checks for the two full-map XZ streams.

use lzma_rust2::XzReader;
use std::io::{self, Read};

/// One verified layout. The output size never comes from the compressed stream.
pub(super) struct Layout {
    /// File stem used in the repository and Cargo output directory.
    pub(super) name: &'static str,
    /// Scanner format and version at the start of the uncompressed directory.
    magic: &'static [u8; 4],
    /// Exact number of bytes accepted for this snapshot.
    pub(super) size: usize,
}

/// The RZT2 terrain directory and chunk payloads.
pub(super) const TERRAIN: Layout = Layout {
    name: "terrain",
    magic: b"RZT2",
    size: 21_337_031,
};

/// The RZS1 object count and single-wall index.
pub(super) const STRUCTURES: Layout = Layout {
    name: "structures",
    magic: b"RZS1",
    size: 13_404_880,
};

/// Restores a single immutable scanner output using bounded memory.
impl Layout {
    /// Decodes `stream` into one fixed-size heap buffer.
    ///
    /// Preset six uses an eight MiB dictionary. Limit decoder memory to
    /// ten MiB in addition to the checked output size. A final read forces
    /// verification of the block checksum, XZ index and footer.
    ///
    /// # Errors
    ///
    /// Rejects a missing CRC64 check, invalid XZ stream, excess dictionary
    /// memory, extra input, incorrect output length or wrong map format.
    pub(super) fn decode(&self, stream: &[u8]) -> io::Result<Box<[u8]>> {
        if !stream.starts_with(b"\xfd7zXZ\x00\x00\x04") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "expected XZ with CRC64",
            ));
        }
        let mut reader = XzReader::new_mem_limit(stream, false, 10 * 1024);
        let mut bytes = vec![0; self.size].into_boxed_slice();
        reader.read_exact(&mut bytes)?;
        if reader.read(&mut [0])? != 0 || !reader.into_inner().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "excess map data",
            ));
        }
        if !bytes.starts_with(self.magic) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unexpected map format",
            ));
        }
        Ok(bytes)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/geometry/packed.rs"]
mod tests;
