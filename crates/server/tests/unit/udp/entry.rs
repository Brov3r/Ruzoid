//! Initial lighting and the shared calendar used at the admission boundary.

use super::{clock, initial_climate};
use std::time::Duration;

/// Two arrivals on either side of midnight see the appropriate date and light.
///
/// # Errors
///
/// Propagates an invalid game clock or unencodable climate snapshot.
///
/// # Panics
///
/// Fails if the calendar or the lighting diverges from the active world clock.
#[test]
fn lighting_follows_active_time() -> anyhow::Result<()> {
    let mut previous = None;
    for (seconds, day, hour) in [(0, 8, 9.0), (675, 8, 12.0), (3375, 9, 0.0), (5400, 9, 9.0)] {
        let time = clock(Duration::from_secs(seconds), 90000, 1_800_000_000)?;
        assert_eq!((time.day, time.hour), (day, hour));
        let sky = initial_climate(time.hour);
        assert_eq!(sky.encode()?.len(), 152);
        if hour == 0.0 {
            assert!(sky.night_strength > 0.9 && sky.ambient < 0.2);
        } else {
            assert!(sky.daylight_strength >= 0.8 && sky.ambient >= 0.8);
            assert_eq!(sky.night_strength, 0.0);
        }
        if let Some(light) = previous {
            if hour == 0.0 {
                assert!(sky.ambient < light);
            } else {
                assert!(sky.ambient > light);
            }
        }
        previous = Some(sky.ambient);
    }
    Ok(())
}
