//! Searchable Build 42.23.0 addresses of stationary storage.
//!
//! The embedded rows contain only the fields needed to identify an endpoint
//! and apply Ruzoid's loot policy. Lookup allocates no heap storage and never
//! reads installed game files. A missing row grants no authority.
//!
//! # Examples
//!
//! ```
//! use world::storage::{lookup, occupied};
//! assert!(lookup([-1, 0, 0], 0, 0).is_none());
//! assert!(!occupied([0, 0, 32]));
//! ```

use crate::loot::Profile;

/// Sorted big-endian X, Y, signed floor, object, slot, profile and instance limit.
static ROWS: &[[u8; 9]] = include_bytes!("../data/storage.bin").as_chunks::<9>().0;

/// A recognized slot with immutable generation parameters. See [crate::storage].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    /// Server-selected storage and room class.
    pub profile: Profile,
    /// Ruzoid instance limit, including nested items.
    pub capacity: u8,
}

/// Returns the number of known object slots, including distinct freezer slots.
///
/// See [crate::storage] for lookup examples.
pub fn count() -> usize {
    ROWS.len()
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
/// Invalid or unknown squares return false. See [crate::storage].
pub fn occupied(square: [i32; 3]) -> bool {
    prefix(square).is_some_and(|key| ROWS.binary_search_by(|row| row[..5].cmp(&key)).is_ok())
}

/// Checks that `object` owns every known compartment on `square`.
///
/// The caller has already resolved slot zero of the requested object.
pub(crate) fn single(square: [i32; 3], object: i16) -> bool {
    let Some(key) = prefix(square) else {
        return false;
    };
    let start = ROWS.partition_point(|row| row[..5] < key[..]);
    ROWS.iter()
        .skip(start)
        .take_while(|row| row[..5] == key)
        .all(|row| i16::from(row[5]) == object)
}

/// Resolves an exact `object` and container `index` at tile `square`.
///
/// No other slot, neighbor or floor can substitute for a missing entry.
/// Invalid references and unknown profile codes yield no slot. See [crate::storage].
pub fn lookup(square: [i32; 3], object: i16, index: i16) -> Option<Slot> {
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
    let i = ROWS.binary_search_by(|row| row[..7].cmp(&key)).ok()?;
    let [.., profile, capacity] = *ROWS.get(i)?;
    (1..=32).contains(&capacity).then_some(Slot {
        profile: Profile::try_from(profile).ok()?,
        capacity,
    })
}

#[cfg(test)]
#[path = "../tests/unit/storage.rs"]
mod tests;
