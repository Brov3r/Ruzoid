//! Searchable Build 42.23.0 addresses of stationary storage.
//!
//! The embedded rows contain only the fields needed to identify an endpoint
//! and apply Ruzoid's loot policy. Call [`prepare`] during startup. Lookups
//! then allocate nothing and read no files. A missing row grants no authority.
//!
//! # Examples
//!
//! ```
//! use world::storage::{lookup, occupied};
//! assert!(lookup([-1, 0, 0], 0, 0).is_none());
//! assert!(!occupied([0, 0, 32]));
//! ```

use crate::loot::Profile;
use std::{io, sync::LazyLock};

mod packing;
mod trough;

/// Passive map declarations and their checked sprite-grid references.
pub use trough::{Trough, trough};

/// Counts of slots, furniture, indoor runs, doors, additional panes and multipart panels.
pub(crate) const COUNTS: [usize; 6] = include!(concat!(env!("OUT_DIR"), "/map_counts.rs"));

/// One low-bit-first flag per storage slot, set when automatic loot is disabled.
static UNSTOCKED: &[u8; COUNTS[0].div_ceil(8)] = include_bytes!("../data/unstocked.bin");

/// Sorted 24-bit row numbers for physical racks, independent of room policy.
static RACKS: &[[u8; 3]] = include_bytes!("../data/racks.bin").as_chunks::<3>().0;

/// The immutable lookup arrays in scanner order.
pub(crate) struct Index {
    /// Big-endian X, Y, signed floor, object, slot, profile and instance limit.
    pub(crate) rows: Box<[[u8; 9]]>,
    /// Big-endian X, Y, signed floor and furniture kind or zero for a bare floor.
    pub(crate) sites: Box<[[u8; 6]]>,
    /// Signed floor, Y, starting X and inclusive horizontal extent.
    pub(crate) runs: Box<[[u8; 6]]>,
    /// X, Y, signed floor, door ordinal and eligibility flags.
    pub(crate) doors: Box<[[u8; 7]]>,
    /// X, Y, signed floor, ordinal and the complete panel role.
    pub(crate) panels: Box<[[u8; 7]]>,
    /// X, Y, signed floor, pane ordinal, stance and damage or landing flags.
    pub(crate) windows: Box<[[u8; 8]]>,
}

/// Publishes all arrays together, including for direct users of the library.
static INDEX: LazyLock<Option<Index>> = LazyLock::new(|| {
    Some(Index {
        rows: packing::unpack(
            include_bytes!(concat!(env!("OUT_DIR"), "/storage.pack")),
            COUNTS[0],
        )?,
        sites: packing::unpack(
            include_bytes!(concat!(env!("OUT_DIR"), "/cartons.pack")),
            COUNTS[1],
        )?,
        runs: packing::unpack(
            include_bytes!(concat!(env!("OUT_DIR"), "/indoor.pack")),
            COUNTS[2],
        )?,
        doors: packing::unpack(
            include_bytes!(concat!(env!("OUT_DIR"), "/doors.pack")),
            COUNTS[3],
        )?,
        panels: packing::unpack(
            include_bytes!(concat!(env!("OUT_DIR"), "/panels.pack")),
            COUNTS[5],
        )?,
        windows: packing::unpack(
            include_bytes!(concat!(env!("OUT_DIR"), "/windows.pack")),
            COUNTS[4],
        )?,
    })
});

/// Returns the shared arrays, or nothing if the embedded streams failed validation.
pub(crate) fn catalog() -> Option<&'static Index> {
    INDEX.as_ref()
}

/// Opens the terrain, structure, storage and furniture indexes once in process memory.
///
/// Call this synchronously before starting network or simulation work.
/// Direct library lookups also initialize on first access. Repeated calls
/// reuse the same arrays. For a disk cache, call [crate::geometry::load_cache]
/// before this function. The library never opens map files on its own.
///
/// # Errors
///
/// Returns an error if any embedded stream cannot be restored.
/// Each directory is published only after validation.
///
/// # Examples
///
/// ```
/// world::storage::prepare()?;
/// assert!(world::storage::count() > 0);
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn prepare() -> io::Result<()> {
    crate::geometry::prepare()?;
    catalog()
        .map(|_| ())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid embedded map indices"))
}

/// A recognized slot with immutable generation parameters. See [crate::storage].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    /// Server-selected class. Check [lookup_with_policy] before generating items.
    pub profile: Profile,
    /// Ruzoid instance limit, including nested items.
    pub capacity: u8,
}

/// Returns the number of known object slots, including distinct freezer slots.
///
/// See [crate::storage] for lookup examples.
pub fn count() -> usize {
    COUNTS[0]
}

/// Converts `square` to its wire-sized lookup prefix, or rejects invalid tiles.
fn prefix([x, y, z]: [i32; 3]) -> Option<[u8; 5]> {
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    if !(-32..=31).contains(&z) {
        return None;
    }
    Some([a, b, c, d, i8::try_from(z).ok()?.to_be_bytes()[0]])
}

/// Tests whether any known storage object occupies `square` in tile coordinates.
///
/// Invalid or unknown squares return false. An unavailable catalog reserves
/// every valid square until the startup error is resolved. See [crate::storage].
pub fn occupied(square: [i32; 3]) -> bool {
    prefix(square).is_some_and(|key| {
        catalog().is_none_or(|map| map.rows.binary_search_by(|row| row[..5].cmp(&key)).is_ok())
    })
}

/// Checks that `object` owns every known compartment on `square`.
///
/// The caller has already resolved slot zero of the requested object.
pub(crate) fn single(square: [i32; 3], object: i16) -> bool {
    let (Some(key), Some(map)) = (prefix(square), catalog()) else {
        return false;
    };
    let start = map.rows.partition_point(|row| row[..5] < key[..]);
    map.rows
        .iter()
        .skip(start)
        .take_while(|row| row[..5] == key)
        .all(|row| i16::from(row[5]) == object)
}

/// Resolves an exact `object` and container `index` at tile `square`.
///
/// No other slot, neighbor or floor can substitute for a missing entry.
/// Invalid references and unknown profile codes yield no slot. See [crate::storage].
pub fn lookup(square: [i32; 3], object: i16, index: i16) -> Option<Slot> {
    lookup_with_policy(square, object, index).map(|(slot, _)| slot)
}

/// Resolves a physical clothing rack by the exact `square`, `object` and `index`.
///
/// Returns false for missing keys, other compartments and ordinary shop
/// counters, including counters with the same loot profile as a rack.
///
/// # Examples
///
/// ```
/// use world::storage::clothing_rack;
/// assert!(clothing_rack([10628, 9911, 0], 2, 0));
/// assert!(!clothing_rack([10636, 9906, 0], 1, 0));
/// ```
pub fn clothing_rack(square: [i32; 3], object: i16, index: i16) -> bool {
    let Some(i) = row_number(square, object, index).and_then(|i| u32::try_from(i).ok()) else {
        return false;
    };
    matches!(i.to_be_bytes(), [0,a,b,c] if RACKS.binary_search(&[a,b,c]).is_ok())
}

/// Returns the sorted row number for the complete lookup key, if present.
fn row_number(square: [i32; 3], object: i16, index: i16) -> Option<usize> {
    let [a, b, c, d, z] = prefix(square)?;
    let key = [
        a,
        b,
        c,
        d,
        z,
        u8::try_from(object).ok()?,
        u8::try_from(index).ok()?,
    ];
    catalog()?
        .rows
        .binary_search_by(|row| row[..7].cmp(&key))
        .ok()
}

/// Resolves an exact slot and whether it is eligible for automatic loot.
///
/// The tile `square`, `object` and compartment `index` follow [lookup].
/// A missing address returns nothing. A false second value requires an
/// initially empty container even when another slot shares its profile.
/// Already saved contents always take precedence.
///
/// # Examples
///
/// ```
/// use world::storage::lookup_with_policy;
/// assert!(matches!(lookup_with_policy([10605, 9964, 1], 1, 0), Some((_, true))));
/// assert!(matches!(lookup_with_policy([10609, 9953, 1], 2, 0), Some((_, false))));
/// ```
pub fn lookup_with_policy(square: [i32; 3], object: i16, index: i16) -> Option<(Slot, bool)> {
    let i = row_number(square, object, index)?;
    let [.., profile, capacity] = *catalog()?.rows.get(i)?;
    let slot = (1..=32).contains(&capacity).then_some(Slot {
        profile: Profile::try_from(profile).ok()?,
        capacity,
    })?;
    let eligible = UNSTOCKED.get(i / 8)? & (1 << (i % 8)) == 0;
    Some((slot, eligible))
}

#[cfg(test)]
#[path = "../tests/unit/storage.rs"]
mod tests;
