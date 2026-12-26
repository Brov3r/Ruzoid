//! Complete map coverage and bounds independent of sparse object placement.

use super::*;

/// Verifies that every source bit grants exactly sixteen 64-tile cells.
///
/// # Panics
///
/// Fails on an invalid embedded index, an incorrect edge or an out-of-range alias.
#[test]
fn source_groups_and_world_boundaries() {
    let map = Coverage::open().unwrap();
    let mut total = 0;
    for y in 0..63 {
        for x in 0..78 {
            let ready = map.loaded([4 * x, 4 * y]);
            for dy in 0..4 {
                for dx in 0..4 {
                    assert_eq!(map.loaded([4 * x + dx, 4 * y + dy]), ready);
                    total += usize::from(ready);
                }
            }
        }
    }
    assert_eq!(total, 65_040);
    assert!(!map.loaded([0, 71]));
    assert!(map.loaded([0, 72]) && map.loaded([3, 75]));
    assert!(map.loaded([168, 160]));
    for cell in [
        [-1, 72],
        [0, -1],
        [312, 72],
        [0, 252],
        [i32::MAX, i32::MAX],
        [i32::MIN, 0],
    ] {
        assert!(!map.loaded(cell));
    }
}

/// Rejects absent, truncated, underpopulated and noncanonical bitmap data.
///
/// # Panics
///
/// Fails if padding can masquerade as a valid completed lot pack.
#[test]
fn missing_and_invalid_cell_bits() {
    /// Move one verified map bit into unused padding without changing the popcount.
    static BAD_PADDING: [u8; 630] = {
        let mut bytes = *include_bytes!("../../../data/cells.bin");
        bytes[180] &= !1;
        bytes[9] |= 128;
        bytes
    };
    assert!(Coverage::validated(&[]).is_none());
    assert!(Coverage::validated(&BAD_PADDING[..629]).is_none());
    assert!(Coverage::validated(&[0; 630]).is_none());
    assert!(Coverage::validated(&BAD_PADDING).is_none());
}
