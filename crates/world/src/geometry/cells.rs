//! Complete lot-pack coverage, independent of the sparse gameplay indices.

use super::{DOOR_CONTROLS, DOORS, SIDES, VISUALS, WINDOW_CONTROLS, WINDOWS, storage};

/// Each source row packs 78 cells into ten bytes, least significant bit first.
const STRIDE: usize = 10;
/// Complete source map height in units of 256 tiles.
const ROWS: usize = 63;
/// Validated source cells at this game build, including cells without indexed objects.
const COUNT: u32 = 4065;

/// Read-only proof of complete base chunks for Build 42.23.0 server cells.
///
/// A source lot pack contains 32 by 32 chunks. One set bit therefore
/// covers four by four server cells, each containing eight by eight chunks.
/// The owner must also finish restoring mutable state before publication.
///
/// # Examples
///
/// ```
/// use world::geometry::Coverage;
/// let map = Coverage::open().ok_or("missing base coverage")?;
/// assert!(map.loaded([168, 160]));
/// assert!(!map.loaded([-1, 160]));
/// # Ok::<(), &'static str>(())
/// ```
#[derive(Clone, Copy)]
pub struct Coverage {
    /// Immutable development scan. No tile contents are retained here.
    bitmap: &'static [u8],
}

/// Validates the complete source map and resolves readiness in constant time.
impl Coverage {
    /// Opens the embedded bitmap synchronously before admission.
    ///
    /// Returns none for incomplete coverage data, unavailable storage or a
    /// sparse address referring outside a completed source cell. Opening can
    /// initialize the shared storage catalog. See [Coverage].
    pub fn open() -> Option<Self> {
        let map = Self::validated(include_bytes!("../../data/cells.bin"))?;
        let index = storage::catalog()?;
        let covers = |x: u8, y: u8| map.source(usize::from(x), usize::from(y));
        if index.rows.iter().any(|&[x, _, y, ..]| !covers(x, y))
            || index.sites.iter().any(|&[x, _, y, ..]| !covers(x, y))
            || DOORS.iter().any(|&[x, _, y, _]| !covers(x & 127, y))
            || WINDOWS
                .iter()
                .chain(SIDES)
                .any(|&[x, _, y, _, _]| !covers(x, y))
            || VISUALS.iter().any(|&[x, _, y, ..]| !covers(x, y))
            || DOOR_CONTROLS
                .iter()
                .chain(WINDOW_CONTROLS)
                .any(|bits| bits & (bits >> 1) & 0x55 != 0)
        {
            return None;
        }
        Some(map)
    }

    /// Rejects missing or extra rows, reserved bits and a wrong count in `bitmap`.
    fn validated(bitmap: &'static [u8]) -> Option<Self> {
        (bitmap.len() == ROWS * STRIDE
            && bitmap
                .iter()
                .skip(STRIDE - 1)
                .step_by(STRIDE)
                .all(|value| value & 0xc0 == 0)
            && bitmap.iter().map(|value| value.count_ones()).sum::<u32>() == COUNT)
            .then_some(Self { bitmap })
    }

    /// Looks up source cell `x`, `y` in 256-tile units. Padding never becomes land.
    fn source(self, x: usize, y: usize) -> bool {
        x < 78
            && y < ROWS
            && self
                .bitmap
                .get(y * STRIDE + x / 8)
                .is_some_and(|bits| bits & (1 << (x % 8)) != 0)
    }

    /// Checks all 64 base chunks of the absolute 64-tile server `cell`.
    ///
    /// Missing and out-of-world cells return false. See [Coverage].
    pub fn loaded(self, cell: [i32; 2]) -> bool {
        let [Ok(x), Ok(y)] = cell.map(usize::try_from) else {
            return false;
        };
        self.source(x / 4, y / 4)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/geometry/cells.rs"]
mod tests;
