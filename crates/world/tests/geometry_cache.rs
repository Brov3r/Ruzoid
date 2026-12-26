//! Exercises cache admission in a process with no prior geometry lookup.

use std::io::{self, Read};
use world::geometry::{load_cache, write_cache};

/// Rejects a stale terrain directory and trailing bytes before a valid load.
///
/// Loading an accepted image must keep every byte, including positions
/// outside the area visited by simulation tests.
///
/// # Errors
///
/// Propagates initialization or output errors.
///
/// # Panics
///
/// Fails on acceptance of stale or oversized input or any changed output.
#[test]
fn validate_before_publication() -> io::Result<()> {
    let terrain = include_bytes!("../data/terrain.bin");
    let structures = include_bytes!("../data/structures.bin");
    let image = || terrain.as_slice().chain(structures.as_slice());
    let mut stale = terrain.to_vec();
    let changed = stale.last_mut().unwrap();
    *changed ^= 1;
    let err = load_cache(stale.as_slice().chain(structures.as_slice())).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    drop(stale);
    let err = load_cache(image().chain([0].as_slice())).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);

    load_cache(image())?;
    world::storage::prepare()?;
    let mut restored = Vec::with_capacity(terrain.len() + structures.len());
    write_cache(&mut restored)?;
    let (ground, objects) = restored.split_at(terrain.len());
    assert!(ground == terrain);
    assert!(objects == structures);
    Ok(())
}
