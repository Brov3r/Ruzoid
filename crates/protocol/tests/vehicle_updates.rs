//! Captured periodic passenger updates from a local Build 42.23.0 session.

mod coverage;

use protocol::objects::{VehicleFlags, VehicleId};

use protocol::reference::{
    Direction::{Client, Server},
    Error,
    Value::{self, Bool, Bytes, F32, F64, I16, I32, U8, U16, Utf},
    decode, encode,
};

/// Validates the complete three-vehicle list before yielding any query.
///
/// # Errors
///
/// Propagates an unexpected rejection of the verified body.
///
/// # Panics
///
/// Fails on an invalid suffix, duplicate, count, entry order or relevance flag.
#[test]
fn three_probes() -> Result<(), protocol::login::Error> {
    use protocol::vehicles::requests;
    let body = include_bytes!("fixtures/vehicles/three-probes.bin");
    let mut list = requests(body)?;
    assert_eq!(list.len(), 3);
    for id in [247, 255, 254] {
        let entry = list.next().unwrap();
        assert_eq!(entry.id, VehicleId(id));
        assert_eq!(entry.flags, VehicleFlags::Relevance);
    }
    assert!(list.next().is_none());
    coverage::record(body);
    for end in 0..body.len() {
        assert!(requests(&body[..end]).is_err());
    }
    let mut extra = body.to_vec();
    extra.push(0);
    assert!(requests(&extra).is_err());
    for (offset, short) in [
        (1, 69_i16),
        (3, 0),
        (3, 33),
        (13, 247),
        (13, -1),
        (13, 32767),
        (15, 2),
    ] {
        let mut bad = *body;
        bad[offset..offset + 2].copy_from_slice(&short.to_be_bytes());
        assert!(requests(&bad).is_err());
    }
    Ok(())
}

/// Checks the four empty slots and the separate end marker in one server update.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete capture or its typed fields.
///
/// # Panics
///
/// Fails on a wrong coordinate, passenger, flag, framing boundary or direction.
#[test]
fn periodic_passengers() -> Result<(), Error> {
    let body = include_bytes!("fixtures/vehicles/passengers.bin");
    let fields = [
        I16(254),
        F32(10730.5),
        F32(10630.87),
        F32(0.33306),
        U16(16384),
        I16(8),
        I16(-1),
        I16(-1),
        I16(-1),
        I16(-1),
        U8(255),
    ];
    assert!(decode(body, Server)? == fields);
    assert_eq!(encode(70, Server, &fields)?, body.as_slice());
    coverage::record(body);
    assert!(decode(body, Client).is_err());
    for end in 0..body.len() {
        assert!(decode(&body[..end], Server).is_err());
    }
    let mut extra = body.to_vec();
    extra.push(0);
    assert!(decode(&extra, Server).is_err());
    for (offset, short) in [
        (3, -1_i16),
        (3, 32767),
        (19, 6),
        (19, 10),
        (21, -2),
        (27, 1024),
    ] {
        let mut bad = *body;
        bad[offset..offset + 2].copy_from_slice(&short.to_be_bytes());
        assert!(decode(&bad, Server).is_err());
    }
    let mut bad = *body;
    bad[29] = 0;
    assert!(decode(&bad, Server).is_err());
    Ok(())
}

/// Checks the same two-place vehicle's visible models and server ownership.
///
/// # Errors
///
/// Propagates an unexpected rejection of either complete sample.
///
/// # Panics
///
/// Fails if the two-place body is treated as four places or model order changes.
#[test]
fn models_and_two_places() -> Result<(), Error> {
    let models = include_bytes!("fixtures/vehicles/models-authority.bin");
    let places = include_bytes!("fixtures/vehicles/passengers-two.bin");
    let header = [I16(242), F32(10790.0), F32(10694.0), F32(0.442_988_04)];
    for (body, tail) in [
        (
            models.as_slice(),
            [
                U16(8256),
                I16(15),
                U8(4),
                U8(18),
                U8(0),
                U8(19),
                U8(0),
                U8(20),
                U8(0),
                U8(21),
                U8(0),
                I32(0),
                I16(-1),
                U8(255),
            ]
            .as_slice(),
        ),
        (
            places.as_slice(),
            [U16(16384), I16(4), I16(-1), I16(-1), U8(255)].as_slice(),
        ),
    ] {
        let expected = [header.as_slice(), tail].concat();
        assert!(decode(body, Server)? == expected);
        assert_eq!(encode(70, Server, &expected)?, body);
        coverage::record(body);
        for end in 0..body.len() {
            assert!(decode(&body[..end], Server).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(decode(&extra, Server).is_err());
    }
    Ok(())
}

/// Checks a complete `sample` and its independent `tail` after the vehicle position.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete example.
///
/// # Panics
///
/// Fails on an incorrect flag, field order, re-encoding or accepted bad boundary.
fn delta(sample: &[u8], tail: &[Value<'_>]) -> Result<(), Error> {
    let fields = decode(sample, Server)?;
    assert!(matches!(fields.as_slice(), [I16(_),F32(_),F32(_),F32(_),rest @ ..] if rest==tail));
    assert_eq!(encode(70, Server, &fields)?, sample);
    coverage::record(sample);
    for end in 0..sample.len() {
        assert!(decode(&sample[..end], Server).is_err());
    }
    let mut extra = sample.to_vec();
    extra.push(255);
    assert!(decode(&extra, Server).is_err());
    Ok(())
}

/// Checks empty, six-place and occupied tails, with and without lamp and sound fields.
///
/// # Errors
///
/// Propagates a mismatch between the captured sample and its supported layout.
#[test]
fn observed_places() -> Result<(), Error> {
    delta(
        include_bytes!("fixtures/vehicles/no-places.bin"),
        &[U16(16384), I16(0), U8(255)],
    )?;
    delta(
        include_bytes!("fixtures/vehicles/six-places.bin"),
        &[
            U16(16384),
            I16(12),
            I16(-1),
            I16(-1),
            I16(-1),
            I16(-1),
            I16(-1),
            I16(-1),
            U8(255),
        ],
    )?;
    delta(
        include_bytes!("fixtures/vehicles/passenger-rear.bin"),
        &[
            U16(16384),
            I16(8),
            I16(-1),
            I16(-1),
            I16(4),
            I16(-1),
            U8(255),
        ],
    )?;
    delta(
        include_bytes!("fixtures/vehicles/lights-driver.bin"),
        &[
            U16(16392),
            I16(15),
            Bool(false),
            Bool(false),
            U8(4),
            Bool(false),
            Bool(false),
            Bool(false),
            Bool(false),
            I16(4),
            I16(-1),
            I16(-1),
            I16(-1),
            U8(255),
        ],
    )?;
    delta(
        include_bytes!("fixtures/vehicles/sound-driver.bin"),
        &[
            U16(17408),
            I16(11),
            U8(0),
            U8(0),
            U8(0),
            I16(4),
            I16(-1),
            I16(-1),
            I16(-1),
            U8(255),
        ],
    )
}

/// Checks both door states and a combined item and window record.
///
/// # Errors
///
/// Propagates rejection of complete updates.
///
/// # Panics
///
/// Fails if a damaged nested length, flag, index or end marker escapes validation.
#[test]
fn body_panels() -> Result<(), Error> {
    for (sample, open) in [
        (include_bytes!("fixtures/vehicles/rear-open.bin"), true),
        (include_bytes!("fixtures/vehicles/rear-closed.bin"), false),
    ] {
        delta(
            sample,
            &[
                U16(512),
                I16(10),
                U8(1),
                U16(6),
                U8(21),
                U16(3),
                Bool(open),
                Bool(false),
                Bool(false),
                U8(255),
                U8(255),
            ],
        )?;
        for offset in [21, 23, 26, 27, 30, 31] {
            let mut bad = *sample;
            bad[offset] = 2;
            assert!(decode(&bad, Server).is_err());
        }
    }
    delta(
        include_bytes!("fixtures/vehicles/door-driver.bin"),
        &[
            U16(16896),
            I16(18),
            U8(1),
            U16(6),
            U8(19),
            U16(3),
            Bool(true),
            Bool(false),
            Bool(false),
            U8(255),
            I16(4),
            I16(-1),
            I16(-1),
            I16(-1),
            U8(255),
        ],
    )?;
    let window = include_bytes!("fixtures/vehicles/part-window.bin");
    delta(
        window,
        &[
            U16(384),
            I16(7),
            U8(14),
            Bool(false),
            U8(255),
            U8(14),
            U8(0),
            Bool(false),
            U8(255),
            U8(255),
        ],
    )?;
    let mut wrong = *window;
    wrong[24] = 15;
    assert!(decode(&wrong, Server).is_err());
    Ok(())
}

/// Keeps all ten entries in a larger request and rejects a duplicate in the last slot.
///
/// # Errors
///
/// Propagates unexpected rejection of the full capture.
///
/// # Panics
///
/// Fails if the count, order or final entry validation changes.
#[test]
fn ten_probes() -> Result<(), protocol::login::Error> {
    let sample = include_bytes!("fixtures/vehicles/ten-probes.bin");
    let list = protocol::vehicles::requests(sample)?;
    assert!(
        list.map(|v| v.id.0)
            .eq([229, 228, 254, 247, 240, 239, 236, 235, 231, 230])
    );
    coverage::record(sample);
    let mut duplicate = *sample;
    duplicate[41..43].copy_from_slice(&sample[5..7]);
    assert!(protocol::vehicles::requests(&duplicate).is_err());
    Ok(())
}

/// Checks ignition changes and all five engine states in the driving trace.
///
/// # Errors
///
/// Propagates rejection of any recorded step.
///
/// # Panics
///
/// Fails if the reason, key boundaries, properties or engine sequence differ.
#[test]
fn trip_ignition() -> Result<(), Error> {
    let off = include_bytes!("fixtures/vehicles/trip-ignition-off.bin");
    let on = include_bytes!("fixtures/vehicles/trip-ignition-on.bin");
    for (sample, present, size) in [(off.as_slice(), false, 51), (on.as_slice(), true, 348)] {
        let mut tail = vec![
            U16(4096),
            I16(size),
            Bool(false),
            Bool(false),
            F32(0.),
            Bool(true),
            Bool(present),
            I32(-1),
            Bool(false),
            Bool(present),
        ];
        if present {
            tail.extend([I32(293), Bytes(&[0; 293])]);
        }
        tail.extend([F32(0.); 6]);
        tail.extend([F32(0.1), F32(0.9), I32(0), Bool(false), U8(255)]);
        delta(sample, &tail)?;
    }
    for offset in [27, 28, 33, 34, 38, 368] {
        let mut invalid = *on;
        invalid[offset] = 2;
        assert!(decode(&invalid, Server).is_err());
    }
    delta(
        include_bytes!("fixtures/vehicles/trip-engine-down.bin"),
        &[
            U16(4),
            I16(14),
            U8(7),
            I32(100),
            I32(72),
            I32(4800),
            U8(6),
            U8(255),
        ],
    )?;
    for (sample, state) in [
        (include_bytes!("fixtures/vehicles/trip-engine-idle.bin"), 0),
        (include_bytes!("fixtures/vehicles/trip-engine-start.bin"), 1),
        (
            include_bytes!("fixtures/vehicles/trip-engine-success.bin"),
            3,
        ),
        (
            include_bytes!("fixtures/vehicles/trip-engine-running.bin"),
            5,
        ),
    ] {
        delta(
            sample,
            &[
                U16(4),
                I16(13),
                U8(state),
                I32(100),
                I32(72),
                I32(4800),
                U8(255),
            ],
        )?;
    }
    Ok(())
}

/// Compares part tables with their enclosing byte counts and adjacent blocks.
///
/// # Errors
///
/// Propagates rejection of a real part update.
///
/// # Panics
///
/// Fails on an accepted length mismatch, corrupt table or unexpected part data.
#[test]
fn trip_parts() -> Result<(), Error> {
    let heater = include_bytes!("fixtures/vehicles/trip-heater.bin");
    delta(
        heater,
        &[
            U16(16),
            I16(45),
            U8(1),
            U16(41),
            U8(11),
            U16(38),
            I32(2),
            U8(0),
            Utf("temperature"),
            U8(1),
            F64(0.),
            U8(0),
            Utf("active"),
            U8(3),
            Bool(true),
            U8(255),
            U8(255),
        ],
    )?;
    let pair = include_bytes!("fixtures/vehicles/trip-two-parts.bin");
    delta(
        pair,
        &[
            U16(16),
            I16(66),
            U8(2),
            U16(62),
            U8(6),
            U16(29),
            I32(1),
            U8(0),
            Utf("contentAmount"),
            U8(1),
            F64(f64::from_bits(0x404b20f640000000)),
            U8(8),
            U16(27),
            I32(1),
            U8(0),
            Utf("temperature"),
            U8(1),
            F64(f64::from_bits(0x4055b39100000000)),
            U8(255),
            U8(255),
        ],
    )?;
    for offset in [20, 21, 23, 26, 30, 58, 86, 87] {
        let mut invalid = *pair;
        invalid[offset] ^= 1;
        assert!(decode(&invalid, Server).is_err());
    }
    delta(
        include_bytes!("fixtures/vehicles/trip-part-use.bin"),
        &[
            U16(48),
            I16(43),
            U8(1),
            U16(30),
            U8(8),
            U16(27),
            I32(1),
            U8(0),
            Utf("temperature"),
            U8(1),
            F64(f64::from_bits(0x404e452040000000)),
            U8(255),
            U8(1),
            I16(5),
            U8(7),
            F32(f32::from_bits(0x3f7ffb69)),
            U8(255),
            U8(255),
        ],
    )?;
    delta(
        include_bytes!("fixtures/vehicles/trip-part-damage.bin"),
        &[
            U16(3088),
            I16(46),
            U8(4),
            U8(0),
            U8(0),
            U8(1),
            I16(5),
            U8(19),
            I32(99),
            U8(255),
            U8(1),
            U16(30),
            U8(8),
            U16(27),
            I32(1),
            U8(0),
            Utf("temperature"),
            U8(1),
            F64(f64::from_bits(0x404ec63cc0000000)),
            U8(255),
            U8(255),
        ],
    )?;
    delta(
        include_bytes!("fixtures/vehicles/trip-part-passenger.bin"),
        &[
            U16(16400),
            I16(38),
            U8(1),
            U16(30),
            U8(8),
            U16(27),
            I32(1),
            U8(0),
            Utf("temperature"),
            U8(1),
            F64(f64::from_bits(0x40583c9b10000000)),
            U8(255),
            I16(4),
            I16(-1),
            U8(255),
        ],
    )
}

/// Keeps the simulated vehicle owner distinct from its actual occupants.
///
/// # Errors
///
/// Propagates rejection of a captured sequence.
///
/// # Panics
///
/// Fails if authorization and seats overlap or a player index is out of bounds.
#[test]
fn trip_owner() -> Result<(), Error> {
    delta(
        include_bytes!("fixtures/vehicles/trip-collision-player.bin"),
        &[U16(24576), I16(6), I32(1), I16(4), U8(255)],
    )?;
    delta(
        include_bytes!("fixtures/vehicles/trip-collision-server.bin"),
        &[U16(24576), I16(6), I32(0), I16(-1), U8(255)],
    )?;
    delta(
        include_bytes!("fixtures/vehicles/trip-models-empty.bin"),
        &[
            U16(24640),
            I16(19),
            U8(4),
            U8(17),
            U8(0),
            U8(18),
            U8(0),
            U8(19),
            U8(0),
            U8(20),
            U8(0),
            I32(0),
            I16(-1),
            I16(-1),
            I16(-1),
            U8(255),
        ],
    )?;
    let control = include_bytes!("fixtures/vehicles/trip-driver-control.bin");
    delta(
        control,
        &[
            U16(25088),
            I16(20),
            U8(1),
            U16(6),
            U8(16),
            U16(3),
            Bool(true),
            Bool(false),
            Bool(false),
            U8(255),
            I32(3),
            I16(4),
            I16(4),
            I16(-1),
            U8(255),
        ],
    )?;
    for offset in [35, 37] {
        let mut invalid = *control;
        invalid[offset] = 4;
        assert!(decode(&invalid, Server).is_err());
    }
    Ok(())
}
