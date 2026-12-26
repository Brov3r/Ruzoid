//! Initial lighting and the shared calendar used at the admission boundary.

use super::{clock, initial_climate};
use std::time::Duration;

/// Daily dry conditions must be repeatable and stay inside the captured snapshot schema.
///
/// # Errors
///
/// Propagates an invalid date or unsupported climate value.
///
/// # Panics
///
/// Fails on constant weather, inconsistent late joins or fog outside morning hours.
#[test]
fn calendar_weather_replay() -> anyhow::Result<()> {
    let mut foggy = false;
    let mut clear = false;
    for day in 0..60 {
        for offset in [0, 675, 3_375, 4_725] {
            let time = clock(Duration::from_secs(day * 5_400 + offset), 0, 0)?;
            let sky = super::climate(&time, 27);
            assert_eq!(sky.encode()?, super::climate(&time, 27).encode()?);
            assert_eq!(sky.precipitation_intensity, 0.0);
            if time.hour == 6.0 {
                foggy |= sky.fog_intensity > 0.0;
                clear |= sky.fog_intensity == 0.0;
            } else {
                assert_eq!(sky.fog_intensity, 0.0);
            }
        }
    }
    assert!(foggy && clear);
    let noon = clock(Duration::from_secs(675), 0, 0)?;
    assert_ne!(
        super::climate(&noon, 27).encode()?,
        super::climate(&noon, 81).encode()?
    );
    Ok(())
}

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

/// Checks the 51-byte weather projection across a ten-minute step, midnight and erosion rollover.
///
/// # Errors
///
/// Propagates clock, weather or field validation failures.
///
/// # Panics
///
/// Fails on an incorrect calendar origin, tick unit or field order.
#[test]
fn entry_weather_counters() -> anyhow::Result<()> {
    use protocol::reference::{
        self, Direction,
        Value::{Bool, F32, I32, U8, Utf},
    };
    for (millis, erosion, ticks, epoch) in [
        (0, 0, 0, 0),
        (37_499, 0, 0, 0),
        (37_500, 0, 1, 0),
        (3_375_000, 0, 90, 1),
        (10_799_999, 0, 287, 2),
        (10_800_000, 1, 0, 2),
    ] {
        let elapsed = Duration::from_millis(millis);
        let time = clock(elapsed, 96400, 1)?;
        let sky = super::climate(&time, 73);
        let body = super::entry_weather(elapsed, &time, &sky)?;
        assert_eq!(body.len(), 51);
        let fields = reference::decode(&body, Direction::Server)?;
        assert!(
            matches!(fields.as_slice(),[U8(12),U8(3),Bool(false),F32(0.),F32(0.24),F32(1.),
            F32(min),F32(max),Utf("sunny"),I32(age),I32(tick),I32(day),U8(0),U8(0),F32(hour)]
            if *min<*max && (*age,*tick,*day)==(erosion,ticks,epoch) && *hour==time.hour)
        );
    }
    Ok(())
}
