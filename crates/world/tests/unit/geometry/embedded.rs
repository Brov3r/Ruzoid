//! Verify the complete scanner snapshots and sharing across repeated preparation.

use super::*;

/// Requires exact equality with the repository inputs and a single immutable allocation per index.
///
/// # Errors
///
/// Propagates failure to open the map or other storage indexes.
///
/// # Panics
///
/// Fails on differing bytes, absent directories or a second set of backing buffers.
#[test]
fn exact_map_bytes_and_reuse() -> io::Result<()> {
    crate::storage::prepare()?;
    let first = directories().unwrap();
    assert!(first.terrain.as_ref() == include_bytes!("../../../data/terrain.bin"));
    assert!(first.structures.as_ref() == include_bytes!("../../../data/structures.bin"));
    crate::storage::prepare()?;
    let shared = std::thread::spawn(|| directories().unwrap())
        .join()
        .unwrap();
    assert!(std::ptr::eq(
        first.terrain.as_ref(),
        shared.terrain.as_ref()
    ));
    assert!(std::ptr::eq(
        first.structures.as_ref(),
        shared.structures.as_ref()
    ));
    Ok(())
}
