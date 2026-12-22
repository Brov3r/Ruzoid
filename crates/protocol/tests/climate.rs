//! Initial lighting and visibility in two official no-Steam joins.
mod coverage;

use protocol::climate::{Error, Snapshot};

/// Reconstructs the clear morning observed in A698 from its individual readings.
fn clear() -> Snapshot {
    Snapshot {
        desaturation: 0.03797814,
        global_light_intensity: 0.3449164,
        night_strength: 0.0,
        precipitation_intensity: 0.0,
        temperature: 17.2392,
        fog_intensity: 0.0,
        wind_intensity: 0.09288969,
        wind_angle_intensity: 0.44729835,
        cloud_intensity: 0.18577938,
        ambient: 0.84566385,
        view_distance: 82.16606,
        daylight_strength: 0.84566385,
        humidity: 0.32855237,
        global_light: [
            0.12383179, 0.199143, 0.2244317, 0.35692075, 0.508497, 0.5748397, 0.6275623, 0.7235008,
        ],
        fog_color: [0.9, 0.9, 0.95, 1.0, 0.9, 0.9, 0.95, 1.0],
        air_mass: 0.5047434,
        air_mass_daily: 0.0,
        air_mass_temperature: -0.22031394,
        wind_power: 0.09288969,
        day_do_fog: false,
        day_fog_strength: 0.2,
    }
}

/// Compares the complete game envelopes for A698 and the foggy B588 morning.
///
/// # Errors
///
/// Propagates an unexpected encoder rejection of a captured weather state.
///
/// # Panics
///
/// Fails if any field differs from its independent wire fixture.
#[test]
fn initial_snapshots() -> Result<(), Error> {
    let fog = Snapshot {
        desaturation: 0.7618019,
        global_light_intensity: 0.8,
        temperature: 21.045792,
        fog_intensity: 0.9522523,
        wind_intensity: 0.05326841,
        wind_angle_intensity: 0.4825175,
        cloud_intensity: 0.0,
        ambient: 0.8535881,
        view_distance: 45.119583,
        daylight_strength: 0.8535881,
        humidity: 1.0,
        global_light: [
            0.29279324, 0.29710183, 0.29726338, 0.77714443, 0.31250215, 0.31608835, 0.31782618,
            0.7970326,
        ],
        air_mass: -0.048847865,
        air_mass_temperature: 0.25550985,
        wind_power: 0.05326841,
        day_do_fog: true,
        day_fog_strength: 0.9522523,
        ..clear()
    };
    for (state, fixture) in [
        (clear(), include_bytes!("fixtures/climate-clear.bin")),
        (fog, include_bytes!("fixtures/climate-fog.bin")),
    ] {
        assert_eq!(state.encode()?, fixture);
        coverage::record(fixture);
    }
    Ok(())
}

/// Rejects invalid values in each group and the unsupported rain branch.
///
/// # Panics
///
/// Fails if a malformed snapshot can be transmitted to the client.
#[test]
fn invalid_snapshots() {
    let mut invalid_color = clear();
    invalid_color.fog_color[7] = f32::NAN;
    for state in [
        invalid_color,
        Snapshot {
            ambient: -0.01,
            ..clear()
        },
        Snapshot {
            precipitation_intensity: 0.1,
            ..clear()
        },
        Snapshot {
            temperature: 81.0,
            ..clear()
        },
        Snapshot {
            wind_angle_intensity: -1.1,
            ..clear()
        },
        Snapshot {
            view_distance: 101.0,
            ..clear()
        },
        Snapshot {
            global_light: [1.01; 8],
            ..clear()
        },
        Snapshot {
            air_mass_daily: f32::INFINITY,
            ..clear()
        },
        Snapshot {
            day_fog_strength: 1.1,
            ..clear()
        },
    ] {
        assert!(state.encode().is_err());
    }
}
