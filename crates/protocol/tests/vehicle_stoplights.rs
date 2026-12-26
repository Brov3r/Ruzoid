//! Independent brake switch requests and four-lamp vehicle updates.

mod coverage;

use protocol::{
    objects::VehicleId,
    reference::{
        Direction::{Client, Server},
        Value::{Bool, F32, I8, I16, I32, U8, U16, Utf},
        decode, encode,
    },
    vehicles::{
        seats::Seat,
        stoplights::command,
        updates::{Authority, Door, Engine, EngineState, Update},
    },
};

/// Checks the primary slot and exact single-argument table in each command.
///
/// # Panics
///
/// Fails on an unexpected value, field order, wrong direction or accepted
/// mutation, truncation or trailing byte.
#[test]
fn primary_stoplight_commands() {
    for (sample, on) in [
        (
            include_bytes!("fixtures/vehicles/stoplights-on-command.bin"),
            true,
        ),
        (
            include_bytes!("fixtures/vehicles/stoplights-off-command.bin"),
            false,
        ),
    ] {
        let fields = [
            I8(0),
            Utf("vehicle"),
            Utf("setStoplightsOn"),
            Bool(true),
            I32(1),
            U8(0),
            Utf("on"),
            U8(3),
            Bool(on),
        ];
        assert_eq!(command(sample), Some(on));
        assert!(decode(sample, Client).unwrap() == fields);
        assert_eq!(encode(198, Client, &fields).unwrap(), sample);
        assert!(decode(sample, Server).is_err());
        coverage::record(sample);
        for end in 0..sample.len() {
            assert_eq!(command(&sample[..end]), None);
        }
        assert_eq!(command(&[sample.as_slice(), &[0]].concat()), None);
        // Every field except the last bit is fixed, including slot and tags.
        for offset in 0..sample.len() {
            let mut bad = *sample;
            bad[offset] ^= 0x80;
            assert_eq!(command(&bad), None, "offset {offset}");
        }
        for (offset, value) in [(3, 1), (3, 255), (30, 0), (34, 2), (40, 1), (41, 2)] {
            let mut bad = *sample;
            bad[offset] = value;
            assert_eq!(command(&bad), None);
        }
    }
}

/// Checks both observed ID 70 bodies with the same four inactive lamps.
///
/// # Panics
///
/// Fails on a mismatched flag, mask, length or accepted malformed update.
#[test]
fn four_light_updates() {
    let update = Update::new(VehicleId(254), [10_730.5, 10_630.87, 0.33306]);
    for (sample, on) in [
        (include_bytes!("fixtures/vehicles/stoplights-on.bin"), true),
        (
            include_bytes!("fixtures/vehicles/stoplights-off.bin"),
            false,
        ),
    ] {
        let fields = [
            I16(254),
            F32(10_730.5),
            F32(10_630.87),
            F32(0.33306),
            U16(8),
            I16(7),
            Bool(false),
            Bool(on),
            U8(4),
            Bool(false),
            Bool(false),
            Bool(false),
            Bool(false),
            U8(255),
        ];
        assert_eq!(update.encode_stoplights(on).unwrap(), sample);
        assert!(decode(sample, Server).unwrap() == fields);
        assert_eq!(encode(70, Server, &fields).unwrap(), sample);
        assert!(decode(sample, Client).is_err());
        coverage::record(sample);
        for end in 0..sample.len() {
            assert!(decode(&sample[..end], Server).is_err());
        }
        assert!(decode(&[sample.as_slice(), &[0]].concat(), Server).is_err());
        for offset in 20..=28 {
            let mut bad = *sample;
            bad[offset] = 2;
            assert!(decode(&bad, Server).is_err(), "offset {offset}");
        }
    }
}

/// Rejects invalid vehicles and attempts to combine the isolated lights mask.
///
/// # Panics
///
/// Fails if another selected field disappears or an invalid pose is encoded.
#[test]
fn isolated_stoplight_validation() {
    let base = Update::new(VehicleId(1), [100., 100., 0.33306]);
    for invalid in [
        Update {
            vehicle: VehicleId(-1),
            ..base
        },
        Update {
            vehicle: VehicleId(i16::MAX),
            ..base
        },
        Update {
            position: [1., -1., 0.1],
            ..base
        },
        Update {
            position: [1., 2., f32::NAN],
            ..base
        },
        Update {
            authority: Some(Authority::Server),
            ..base
        },
        Update {
            passengers: Some([None; 4]),
            ..base
        },
        Update {
            door: Some(Door {
                seat: Seat(0),
                open: true,
            }),
            ..base
        },
        Update {
            engine: Some(Engine {
                state: EngineState::Running,
                quality: 100,
                loudness: 32,
                power: 4000,
            }),
            ..base
        },
    ] {
        assert!(invalid.encode_stoplights(true).is_err());
    }
}
