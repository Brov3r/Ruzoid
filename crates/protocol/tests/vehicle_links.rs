//! Captured towing and collision authority messages from a Build 42.23.0 trip.

mod coverage;

use protocol::reference::{
    Direction::{self, Client, Server},
    Error,
    Value::{self, Bool, I16, Utf},
    decode, encode,
};

/// Server attachment of two vehicles at their trailer points.
const ATTACH: &[u8] = include_bytes!("fixtures/vehicles/link-attach.bin");

/// Server removal of the same ordered pair.
const DETACH: &[u8] = include_bytes!("fixtures/vehicles/link-detach.bin");

/// Client request for temporary simulation authority by player zero.
const COLLIDE: &[u8] = include_bytes!("fixtures/vehicles/link-collide.bin");

/// Client release of a vehicle without a driver.
const RELEASE: &[u8] = include_bytes!("fixtures/vehicles/link-release.bin");

/// Checks a complete captured `body` against independently specified `fields`.
///
/// The game ordinal `id` and `sender` select the expected encoding. Only
/// the original sanitized envelope contributes to coverage.
///
/// # Panics
///
/// Fails on a layout mismatch or acceptance of the wrong direction or size.
fn check(body: &[u8], id: u16, sender: Direction, fields: &[Value<'_>]) {
    assert!(decode(body, sender).is_ok_and(|values| values == fields));
    assert_eq!(encode(id, sender, fields).unwrap(), body);
    let other = if sender == Server { Client } else { Server };
    assert!(matches!(decode(body, other), Err(Error::Direction)));
    for end in 0..body.len() {
        assert!(decode(&body[..end], sender).is_err());
    }
    let mut extra = body.to_vec();
    extra.push(0);
    assert!(matches!(decode(&extra, sender), Err(Error::Length)));
    coverage::record(body);
}

/// Checks vehicle order and the two attachment names absent from detach.
///
/// # Panics
///
/// Fails if the two server messages no longer describe the captured pair.
#[test]
fn towing_pair() {
    check(
        ATTACH,
        73,
        Server,
        &[I16(1), I16(2), Utf("trailer"), Utf("trailer")],
    );
    check(DETACH, 74, Server, &[I16(1), I16(2)]);
}

/// Checks that an absent driver and player zero have different wire values.
///
/// # Panics
///
/// Fails if either observed client report is rejected or misinterpreted.
#[test]
fn collision_and_driverless_release() {
    check(COLLIDE, 77, Client, &[I16(2), I16(0), Bool(true)]);
    check(RELEASE, 77, Client, &[I16(2), I16(-1), Bool(false)]);
}

/// Rejects invalid map indices in every supported vehicle position.
///
/// # Panics
///
/// Fails if a missing or out-of-range map entry is accepted.
#[test]
fn vehicle_indices() {
    for (body, sender, offset) in [
        (ATTACH, Server, 3),
        (ATTACH, Server, 5),
        (DETACH, Server, 3),
        (DETACH, Server, 5),
        (COLLIDE, Client, 3),
        (RELEASE, Client, 3),
    ] {
        for id in [-1, i16::MAX] {
            let mut changed = body.to_vec();
            changed[offset..offset + 2].copy_from_slice(&id.to_be_bytes());
            assert!(decode(&changed, sender).is_err());
        }
    }
}

/// Checks that only release allows an absent driver and flags are canonical.
///
/// # Panics
///
/// Fails if an invalid driver or collision flag can request authority.
#[test]
fn collision_fields() {
    for (player, flag) in [(-1_i16, 1), (-2, 0), (1024, 1), (0, 2)] {
        let mut changed = COLLIDE.to_vec();
        changed[5..7].copy_from_slice(&player.to_be_bytes());
        changed[7] = flag;
        assert!(decode(&changed, Client).is_err());
    }
}
