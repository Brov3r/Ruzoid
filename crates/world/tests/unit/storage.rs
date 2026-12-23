//! Invariants of the generated protocol address set.

use super::*;

/// Checks framing, ordering, unique keys, supported policies and index bounds.
///
/// # Panics
///
/// Fails on an empty, ambiguous, malformed or inaccessible catalog.
#[test]
fn address_catalog() {
    assert_eq!(include_bytes!("../../data/storage.bin").len(), count() * 9);
    assert!(!ROWS.is_empty());
    assert!(ROWS.windows(2).all(|pair| pair[0][..7] < pair[1][..7]));
    for &[a, b, c, d, z, object, index, profile, capacity] in ROWS {
        let tile = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let slot = lookup(tile, i16::from(object), i16::from(index)).unwrap();
        assert_eq!(slot.profile, Profile::try_from(profile).unwrap());
        assert_eq!(slot.capacity, capacity);
        assert!(occupied(tile));
    }
    for coordinate in [-1, 65536] {
        assert!(!occupied([coordinate, 0, 0]));
        assert!(lookup([0, coordinate, 0], 0, 0).is_none());
    }
}
