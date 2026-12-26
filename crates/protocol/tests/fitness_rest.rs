//! Stock exercise and rest requests on the generic timed-action path.

mod coverage;

use protocol::equipment::{ActionId, Error, Packet, Source};

/// Burpees with a five-entry exercise table and sanitized display strings.
const BURPEES: &[u8] = include_bytes!("fixtures/equipment/fitness-burpees.bin");
/// Sit-ups with shorter strings and a different numeric modifier.
const SITUP: &[u8] = include_bytes!("fixtures/equipment/fitness-situp.bin");
/// Rest on furniture at a relocated square.
const REST: &[u8] = include_bytes!("fixtures/equipment/rest.bin");

/// Verifies the two nested ordinary tables and one stationary object request.
///
/// # Errors
///
/// Propagates a failure to decode or re-encode a complete stock request.
///
/// # Panics
///
/// Fails if the decoder changes an action reference, kind or argument boundary.
#[test]
fn fitness_rest_tables() -> Result<(), Error> {
    for (body, reference, kind, start, count) in [
        (BURPEES, 17, "ISFitnessAction", 26, 5_i32),
        (SITUP, 18, "ISFitnessAction", 26, 5),
        (REST, 19, "ISRestAction", 23, 3),
    ] {
        let packet = Packet::decode(body, Source::Client)?;
        assert!(matches!(
            packet,
            Packet::TimedRequest { action, kind: key, name: "", arguments }
                if action == ActionId(reference) && key == kind && arguments == &body[start..]
        ));
        assert_eq!(body[start..start + 4], count.to_be_bytes());
        if body == REST {
            assert_eq!(body[49..53], [7, 1, 0, 2]);
            assert_eq!(body[53..57], 1200_i32.to_be_bytes());
            assert_eq!(body[57..61], 3400_i32.to_be_bytes());
            assert_eq!(body[78..], [5, 1]);
        } else {
            let (time, table, modifier, value) = if body == BURPEES {
                (80, 98, 272, 0.8_f64)
            } else {
                (78, 96, 215, 1.0)
            };
            assert_eq!(body[time..time + 8], 10_f64.to_be_bytes());
            assert_eq!(body[table..table + 5], [3, 0, 0, 0, 5]);
            assert_eq!(body[modifier..modifier + 8], value.to_be_bytes());
        }
        assert_eq!(packet.encode()?, body);
        coverage::record(body);
    }
    Ok(())
}

/// Excludes incomplete, oversized, malformed and nonfinite argument values.
///
/// # Panics
///
/// Fails if a damaged exercise or rest table survives the generic decoder.
#[test]
fn fitness_rest_invalid_tables() {
    for body in [BURPEES, SITUP, REST] {
        for end in 0..body.len() {
            assert!(Packet::decode(&body[..end], Source::Client).is_err());
        }
        assert!(Packet::decode(&[body, &[0]].concat(), Source::Client).is_err());
        assert!(Packet::decode(body, Source::Server).is_err());
    }
    for (body, offset) in [(BURPEES, 80), (SITUP, 78), (BURPEES, 272), (SITUP, 215)] {
        let mut bad = body.to_vec();
        bad[offset..offset + 8].copy_from_slice(&f64::NAN.to_be_bytes());
        assert!(Packet::decode(&bad, Source::Client).is_err());
    }
    for (body, offset, value) in [
        (BURPEES, 102, 65),
        (SITUP, 96, 255),
        (REST, 42, 1),
        (REST, 50, 0),
        (REST, 79, 2),
    ] {
        let mut bad = body.to_vec();
        bad[offset] = value;
        assert!(Packet::decode(&bad, Source::Client).is_err());
    }
}
