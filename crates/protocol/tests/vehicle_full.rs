//! Captured populated vehicle save boundaries in Build 42.23.0.

mod coverage;

use protocol::reference::{
    Direction::{Client, Server},
    Error,
    Value::*,
    decode, encode,
};

/// Complete sanitized ID 69 envelope with the original nested lengths.
const CAR: &[u8] = include_bytes!("fixtures/vehicles/car-normal.bin");

/// Checks a complete CarNormal with installed items, cargo, radio and four empty seats.
///
/// # Panics
///
/// Fails if typed fields lose their boundaries, redactions or original wire order.
#[test]
fn populated_car() {
    let fields = decode(CAR, Server).unwrap();
    assert_eq!(CAR.len(), 5295);
    assert!(matches!(
        fields.as_slice(),
        [I16(1), F32(_), F32(_), F32(_), Bool(true), U8(33), ..]
    ));
    assert!(fields.contains(&Utf("Base.CarNormal")));
    assert!(fields.windows(7).any(|s| matches!(s,
        [I16(41), Utf("TrunkDoor"), Bool(_), F32(_), Bool(true), I32(16), Bytes(bytes)]
        if *bytes == &CAR[143..159]
    )));
    assert!(fields.windows(6).any(|s| matches!(
        s,
        [
            Utf("TruckBed"),
            Bool(true),
            I16(1),
            I32(1),
            I32(16),
            Bytes(_)
        ]
    )));
    let mut items = 0;
    for pair in fields.windows(2) {
        if let [I32(size), Bytes(saved)] = pair {
            assert_eq!(usize::try_from(*size).unwrap(), saved.len());
            assert!(saved.iter().all(|byte| *byte == 0));
            items += 1;
        }
    }
    assert_eq!(items, 49);
    assert_eq!(
        fields
            .iter()
            .filter(|v| **v == Utf("contentAmount"))
            .count(),
        11
    );
    assert!(fields.windows(5).any(|s| matches!(s,
        [Bool(true), I32(10), I32(4), Utf(name), I32(90000)] if name.len() == 36
    )));
    assert!(fields.windows(7).any(|s| matches!(
        s,
        [
            Utf("HeadlightLeft"),
            Bool(_),
            F32(_),
            Bool(true),
            I32(16),
            Bytes(_),
            Bool(false)
        ]
    )));
    assert!(fields.ends_with(&[U8(255), I16(-1), I16(-1), I16(-1), I16(-1)]));
    assert_eq!(encode(69, Server, &fields).unwrap(), CAR);
    coverage::record(CAR);
}

/// Rejects every truncated prefix, trailing data and the wrong sender.
///
/// # Panics
///
/// Fails if a shorter seat count can be inferred from remaining bytes.
#[test]
fn envelope_bounds() {
    assert!(matches!(decode(CAR, Client), Err(Error::Direction)));
    for end in 0..CAR.len() {
        assert!(
            decode(&CAR[..end], Server).is_err(),
            "accepted prefix {end}"
        );
    }
    let mut longer = CAR.to_vec();
    longer.extend_from_slice(&(-1_i16).to_be_bytes());
    assert!(matches!(decode(&longer, Server), Err(Error::Length)));
}

/// Checks invalid counts and conditional fields at observed capture offsets.
///
/// # Panics
///
/// Fails when a malformed nested block, invalid identity or occupied seat passes.
#[test]
fn populated_car_rejects_malformed_fields() {
    let reject = |offset: usize, value: &[u8]| {
        let mut body = CAR.to_vec();
        body[offset..offset + value.len()].copy_from_slice(value);
        assert!(
            decode(&body, Server).is_err(),
            "accepted change at {offset}"
        );
    };
    reject(3, &(-1_i16).to_be_bytes());
    reject(18, &[32]);
    reject(66, b"Fake");
    reject(120, &40_i16.to_be_bytes());
    reject(139, &7_i32.to_be_bytes());
    reject(139, &i32::MAX.to_be_bytes());
    reject(188, &[1]);
    reject(237, b"X");
    reject(246, &(-1_i16).to_be_bytes());
    reject(248, &0_i32.to_be_bytes());
    reject(248, &i32::MAX.to_be_bytes());
    reject(252, &(-1_i32).to_be_bytes());
    reject(278, &4097_i32.to_be_bytes());
    reject(282, &[2]);
    reject(4525, &[2]);
    reject(4526, &3_i32.to_be_bytes());
    reject(4530, &i32::MAX.to_be_bytes());
    reject(4698, &[2]);
    reject(4699, &f32::NAN.to_be_bytes());
    reject(5099, &2_i16.to_be_bytes());
    reject(5162, &123_i16.to_be_bytes());
    reject(5220, &5_i16.to_be_bytes());
    reject(5286, &[0]);
    reject(5287, &1_i16.to_be_bytes());
}
