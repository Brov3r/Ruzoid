//! Opt-in release timing of startup and repeated access to the loaded map.

use std::{
    hint::black_box,
    io::{self, Write},
    time::Instant,
};
use world::geometry::{structures, terrain};

/// Reads terrain and object counts at every indexed door and its immediate neighbors.
///
/// Returns a repeatable aggregate of object counts and available floors for `doors`.
fn sweep(doors: &[[u8; 7]]) -> u64 {
    let mut total = 0;
    for &[a, b, c, d, z, _, _] in doors {
        let x = i32::from(u16::from_be_bytes([a, b]));
        let y = i32::from(u16::from_be_bytes([c, d]));
        let level = i32::from(i8::from_be_bytes([z]));
        for (u, v) in [(x, y), (x - 1, y), (x, y - 1)] {
            let square = black_box([u, v, level]);
            let tile = black_box(terrain::tile(square));
            total += u64::from(tile.is_some_and(|t| t.floor));
            total += u64::from(black_box(structures::count(square)).unwrap_or_default());
        }
    }
    total
}

/// Reports cold preparation and warm directory access in separate intervals.
///
/// Run alone in a fresh process. Warm the complete workload before measuring.
///
/// # Errors
///
/// Propagates initialization or output errors.
///
/// # Panics
///
/// Fails on a partial door record or any difference between sweeps.
#[test]
#[ignore = "manual release timing, see docs/PERFORMANCE.md"]
fn map_lookup_cost() -> io::Result<()> {
    let (doors, tail) = include_bytes!("../data/map-doors.bin").as_chunks::<7>();
    assert!(tail.is_empty() && !doors.is_empty());
    let start = Instant::now();
    world::storage::prepare()?;
    let setup = start.elapsed();
    let expected = sweep(doors);
    let mut samples = [0; 11];
    for sample in &mut samples {
        let start = Instant::now();
        let actual = sweep(black_box(doors));
        *sample = start.elapsed().as_micros();
        assert_eq!(actual, expected);
    }
    samples.sort_unstable();
    writeln!(
        io::stdout().lock(),
        "prepare_us={} positions={} aggregate={} median_us={}",
        setup.as_micros(),
        doors.len() * 3,
        expected,
        samples[5]
    )
}
