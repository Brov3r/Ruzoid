//! Recorded CarNormal headlight and horn commands with independent vehicle updates.

mod coverage;

use protocol::{
    objects::VehicleId,
    reference::{
        Direction::{Client, Server},
        Value::{Bool, F32, I8, I16, I32, U8, U16, Utf},
        decode, encode,
    },
    vehicles::{
        signals::{headlights, horn},
        stoplights,
        updates::{Authority, Update},
    },
};

/// Rejects changes to the common fields and every truncated or padded `sample`.
///
/// # Panics
///
/// Fails if a malformed client message reaches either switch.
fn malformed(sample: &[u8]) {
    let reject = |bytes: &[u8]| {
        assert_eq!(horn(bytes), None);
        assert_eq!(headlights(bytes), None);
    };
    for end in 0..sample.len() {
        reject(&sample[..end]);
    }
    reject(&[sample, &[0]].concat());
    for offset in 0..sample.len() {
        let mut bad = sample.to_vec();
        bad[offset] ^= 0x80;
        reject(&bad);
    }
    for slot in [1, 255] {
        let mut foreign = sample.to_vec();
        foreign[3] = slot;
        reject(&foreign);
    }
}

/// Checks the captured headlight request and its source-derived inverse.
///
/// # Panics
///
/// Fails on a wrong slot, name, table type, boolean or command collision.
#[test]
fn primary_headlights() {
    let sample = include_bytes!("fixtures/vehicles/headlights-on-command.bin");
    let fields = [
        I8(0),
        Utf("vehicle"),
        Utf("setHeadlightsOn"),
        Bool(true),
        I32(1),
        U8(0),
        Utf("on"),
        U8(3),
        Bool(true),
    ];
    assert_eq!(headlights(sample), Some(true));
    assert_eq!(horn(sample), None);
    assert_eq!(stoplights::command(sample), None);
    assert!(decode(sample, Client).unwrap() == fields);
    assert_eq!(encode(198, Client, &fields).unwrap(), sample);
    assert!(decode(sample, Server).is_err());
    coverage::record(sample);
    malformed(sample);
    let mut off = *sample;
    off[41] = 0;
    assert_eq!(headlights(&off), Some(false));
    off[41] = 2;
    assert_eq!(headlights(&off), None);
    assert_eq!(
        headlights(include_bytes!(
            "fixtures/vehicles/stoplights-on-command.bin"
        )),
        None
    );
}

/// Checks the distinct string values for both observed horn commands.
///
/// # Panics
///
/// Fails on an invalid command shape, value or direction.
#[test]
fn primary_horn() {
    for (sample, state, on) in [
        (
            include_bytes!("fixtures/vehicles/horn-start-command.bin").as_slice(),
            "start",
            true,
        ),
        (
            include_bytes!("fixtures/vehicles/horn-stop-command.bin").as_slice(),
            "stop",
            false,
        ),
    ] {
        let fields = [
            I8(0),
            Utf("vehicle"),
            Utf("onHorn"),
            Bool(true),
            I32(1),
            U8(0),
            Utf("state"),
            U8(0),
            Utf(state),
        ];
        assert_eq!(horn(sample), Some(on));
        assert_eq!(headlights(sample), None);
        assert!(decode(sample, Client).unwrap() == fields);
        assert_eq!(encode(198, Client, &fields).unwrap(), sample);
        assert!(decode(sample, Server).is_err());
        coverage::record(sample);
        malformed(sample);
    }
}

/// Returns the common vehicle pose of the independent light and sound samples.
fn car() -> Update {
    Update::new(VehicleId(254), [10_730.5, 10_630.87, 0.33306])
}

/// Compares the complete horn-only mask and both independent mode bytes.
///
/// # Panics
///
/// Fails on a changed header, flag, length, mode, invalid direction or framing.
#[test]
fn isolated_horn_updates() {
    for (sample, on) in [
        (include_bytes!("fixtures/vehicles/horn-off.bin"), false),
        (include_bytes!("fixtures/vehicles/horn-on.bin"), true),
    ] {
        let fields = [
            I16(254),
            F32(10_730.5),
            F32(10_630.87),
            F32(0.33306),
            U16(1024),
            I16(3),
            U8(if on { 4 } else { 0 }),
            U8(0),
            U8(0),
            U8(255),
        ];
        assert_eq!(car().encode_horn(on).unwrap(), sample);
        assert!(decode(sample, Server).unwrap() == fields);
        assert_eq!(encode(70, Server, &fields).unwrap(), sample);
        assert!(decode(sample, Client).is_err());
        coverage::record(sample);
        for end in 0..sample.len() {
            assert!(decode(&sample[..end], Server).is_err());
        }
        assert!(decode(&[sample.as_slice(), &[0]].concat(), Server).is_err());
        for (offset, value) in [(20, 2), (21, 2), (21, 16), (24, 0)] {
            let mut bad = *sample;
            bad[offset] = value;
            assert!(decode(&bad, Server).is_err());
        }
    }
}

/// Checks that braking cannot extinguish powered lights or power a dead battery.
///
/// # Panics
///
/// Fails if any field outside the headlight switch and four lamp flags changes.
#[test]
fn powered_lamps_and_brakes() {
    for (sample, brakes) in [
        (
            include_bytes!("fixtures/vehicles/stoplights-off.bin"),
            false,
        ),
        (include_bytes!("fixtures/vehicles/stoplights-on.bin"), true),
    ] {
        assert_eq!(car().encode_lights(false, brakes).unwrap(), sample);
        let mut expected = *sample;
        expected[21] = 1;
        assert_eq!(
            car().encode_lights_with_power(true, brakes, false).unwrap(),
            expected
        );
        expected[24..28].fill(1);
        assert_eq!(car().encode_lights(true, brakes).unwrap(), expected);
        assert!(decode(&expected, Server).is_ok());
    }
    for invalid in [
        Update {
            vehicle: VehicleId(i16::MAX),
            ..car()
        },
        Update {
            position: [1., 2., f32::NAN],
            ..car()
        },
        Update {
            authority: Some(Authority::Server),
            ..car()
        },
    ] {
        assert!(invalid.encode_lights(true, true).is_err());
        assert!(invalid.encode_horn(true).is_err());
    }
}
