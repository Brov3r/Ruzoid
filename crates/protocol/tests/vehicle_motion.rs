//! Recorded vehicle samples with four wheels and without wheels.

mod coverage;

use protocol::{
    objects::VehicleId,
    reference::{self, Direction},
    vehicles::motion::{Delivery, Motion, Transmission, WheellessMotion},
};

/// Expected field values read from the owner trip in capture order.
struct Sample {
    /// Full sanitized client envelope.
    body: &'static [u8],
    /// Transport selection from the game ID.
    delivery: Delivery,
    /// Shifted simulation time in milliseconds.
    time: i64,
    /// Gear from the transmission ordinal.
    transmission: Transmission,
    /// First wheel steering bits.
    steering: u32,
    /// Signed speed bits in kilometers per hour.
    speed: u32,
}

/// Complete real reports with a shared translation and clock offset.
const SAMPLES: &[Sample] = &[
    Sample {
        body: include_bytes!("fixtures/vehicles/motion-initial.bin"),
        delivery: Delivery::Unreliable,
        time: 592721,
        transmission: Transmission::Neutral,
        steering: 0x00000000,
        speed: 0x3f58d5b3,
    },
    Sample {
        body: include_bytes!("fixtures/vehicles/motion-idle.bin"),
        delivery: Delivery::Reliable,
        time: 599941,
        transmission: Transmission::Neutral,
        steering: 0x00000000,
        speed: 0x3ca7f774,
    },
    Sample {
        body: include_bytes!("fixtures/vehicles/motion-stop.bin"),
        delivery: Delivery::Reliable,
        time: 612441,
        transmission: Transmission::Neutral,
        steering: 0x00000000,
        speed: 0x00000000,
    },
    Sample {
        body: include_bytes!("fixtures/vehicles/motion-turn.bin"),
        delivery: Delivery::Unreliable,
        time: 616921,
        transmission: Transmission::Forward(2),
        steering: 0x3f2ae45a,
        speed: 0x41b9f666,
    },
    Sample {
        body: include_bytes!("fixtures/vehicles/motion-drive.bin"),
        delivery: Delivery::Reliable,
        time: 619921,
        transmission: Transmission::Forward(3),
        steering: 0x00000000,
        speed: 0x41f634a7,
    },
    Sample {
        body: include_bytes!("fixtures/vehicles/motion-steer.bin"),
        delivery: Delivery::Reliable,
        time: 647871,
        transmission: Transmission::Forward(1),
        steering: 0xbf5fdad2,
        speed: 0x4023a16f,
    },
    Sample {
        body: include_bytes!("fixtures/vehicles/motion-reverse.bin"),
        delivery: Delivery::Reliable,
        time: 661891,
        transmission: Transmission::Reverse,
        steering: 0xbe812bdc,
        speed: 0xc039252f,
    },
    Sample {
        body: include_bytes!("fixtures/vehicles/motion-backing.bin"),
        delivery: Delivery::Unreliable,
        time: 662041,
        transmission: Transmission::Reverse,
        steering: 0x00000000,
        speed: 0xc05dbd6b,
    },
];

/// Checks the typed and reference codecs against independent capture fields.
///
/// # Errors
///
/// Propagates a failure to decode or re-encode a sanitized owner report.
///
/// # Panics
///
/// Fails on a wrong vehicle, gear, steering, speed, time or serialized byte.
#[test]
fn owner_trip() -> Result<(), Box<dyn std::error::Error>> {
    for sample in SAMPLES {
        let body = sample.body;
        let report = Motion::decode(body)?;
        assert_eq!(report.vehicle, VehicleId(222));
        assert_eq!(report.delivery, sample.delivery);
        assert_eq!(report.time_ms, sample.time);
        assert_eq!(report.transmission, sample.transmission);
        assert_eq!(report.wheels[0].steering.to_bits(), sample.steering);
        assert_eq!(report.speed_kmh.to_bits(), sample.speed);
        assert_eq!(report.encode()?, body);
        let fields = reference::decode(body, Direction::Client)?;
        assert_eq!(
            reference::encode(u16::from(body[2]), Direction::Client, &fields)?,
            body
        );
        coverage::record(body);
    }
    Ok(())
}

/// Distinguishes the complete zero-wheel frame 6444 from a truncated four-wheel report.
///
/// # Errors
///
/// Propagates an unexpected decode or encoding failure.
///
/// # Panics
///
/// Fails on an unexpected pose, wheel count, speed location or accepted malformed input.
#[test]
fn collision_without_wheels() -> Result<(), Box<dyn std::error::Error>> {
    let body = include_bytes!("fixtures/vehicles/motion-no-wheels.bin");
    let sample = WheellessMotion::decode(body)?;
    assert_eq!(sample.vehicle, VehicleId(218));
    assert_eq!(sample.time_ms, 719691);
    assert_eq!(sample.position, [1420., 1900., 0.096]);
    assert_eq!(sample.transmission, Transmission::Neutral);
    assert_eq!(sample.speed_kmh, 0.0);
    assert_eq!(sample.encode()?, body);
    let fields = reference::decode(body, Direction::Client)?;
    assert_eq!(reference::encode(72, Direction::Client, &fields)?, body);
    coverage::record(body);
    assert!(Motion::decode(body).is_err());
    assert!(WheellessMotion::decode(&SAMPLES[0].body[..72]).is_err());
    for end in 0..body.len() {
        assert!(WheellessMotion::decode(&body[..end]).is_err());
    }
    for (offset, value) in [(2, 71), (3, 255), (66, 255), (67, 4)] {
        let mut bad = *body;
        bad[offset] = value;
        assert!(WheellessMotion::decode(&bad).is_err());
    }
    let mut extra = body.to_vec();
    extra.push(0);
    assert!(WheellessMotion::decode(&extra).is_err());
    assert!(
        WheellessMotion {
            delivery: Delivery::Reliable,
            ..sample
        }
        .encode()
        .is_err()
    );
    Ok(())
}

/// Checks axis order, wheel stride, engine and throttle at frame 860.
///
/// # Errors
///
/// Propagates an unexpected capture decode failure.
///
/// # Panics
///
/// Fails if a physical field is swapped or loses precision.
#[test]
fn drive_fields() -> Result<(), protocol::login::Error> {
    let m = Motion::decode(include_bytes!("fixtures/vehicles/motion-drive.bin"))?;
    assert_eq!(
        m.position.map(f32::to_bits),
        [0x449d73b8, 0x44ce6788, 0x3ea0332f]
    );
    assert_eq!(
        m.rotation.map(f32::to_bits),
        [0xbc320fba, 0xbc4a9fa9, 0xba354f88, 0x3f7ff71a]
    );
    assert_eq!(
        m.velocity.map(f32::to_bits),
        [0xbe587743, 0x3dcb66cb, 0x41091b77]
    );
    assert_eq!(m.engine_speed.to_bits(), 0x45521ffc);
    assert_eq!(m.throttle, 1.0);
    assert_eq!(m.wheels[0].rotation.to_bits(), 0x4496b4fb);
    assert_eq!(m.wheels[0].skid, 1.0);
    assert_eq!(m.wheels[0].suspension.to_bits(), 0x3e86cea0);
    assert_eq!(m.wheels[3].suspension, 0.21140127);
    Ok(())
}

/// Exercises exact framing, enum bounds and every floating-point offset.
///
/// # Errors
///
/// Propagates failure to read a complete fixture before mutation.
///
/// # Panics
///
/// Fails if malformed input or locally constructed invalid values survive.
#[test]
fn malformed_motion() -> Result<(), protocol::login::Error> {
    for sample in &SAMPLES[..2] {
        let body = sample.body;
        for end in 0..body.len() {
            assert!(Motion::decode(&body[..end]).is_err());
        }
        assert!(Motion::decode(&[body, &[0]].concat()).is_err());
        for (offset, value) in [
            (0, 0),
            (2, 70),
            (3, 255),
            (65, 10),
            (66, 255),
            (67, 3),
            (67, 5),
        ] {
            let mut bad = body.to_vec();
            bad[offset] = value;
            assert!(Motion::decode(&bad).is_err());
        }
        for offset in (13..65).step_by(4).chain((68..136).step_by(4)) {
            let mut bad = body.to_vec();
            bad[offset..offset + 4].copy_from_slice(&f32::NAN.to_be_bytes());
            assert!(Motion::decode(&bad).is_err());
        }
    }
    let sample = Motion::decode(SAMPLES[0].body)?;
    for invalid in [
        Motion {
            vehicle: VehicleId(i16::MAX),
            ..sample
        },
        Motion {
            transmission: Transmission::Forward(0),
            ..sample
        },
        Motion {
            transmission: Transmission::Forward(9),
            ..sample
        },
        Motion {
            speed_kmh: f32::INFINITY,
            ..sample
        },
    ] {
        assert!(invalid.encode().is_err());
    }
    Ok(())
}
