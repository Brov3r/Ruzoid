//! Passenger transitions captured during the Build 42.23.0 local vehicle run.

mod coverage;

use protocol::{
    connected::OnlineId,
    login::Error,
    objects::VehicleId,
    vehicles::seats::{Action, Change, Inside, Seat},
};

/// Client request, sanitized server confirmation and expected seat action.
const CHANGES: &[(&[u8], &[u8], Action)] = &[
    (
        include_bytes!("fixtures/vehicles/seat-enter.bin"),
        include_bytes!("fixtures/vehicles/seat-enter-update.bin"),
        Action::Enter { to: Seat(2) },
    ),
    (
        include_bytes!("fixtures/vehicles/seat-switch.bin"),
        include_bytes!("fixtures/vehicles/seat-switch-update.bin"),
        Action::Switch {
            from: Seat(2),
            to: Seat(0),
        },
    ),
    (
        include_bytes!("fixtures/vehicles/seat-exit.bin"),
        include_bytes!("fixtures/vehicles/seat-exit-update.bin"),
        Action::Exit { from: Seat(0) },
    ),
];

/// Client placement report after completing entry.
const INSIDE: &[u8] = include_bytes!("fixtures/vehicles/seat-inside.bin");

/// Checks each local slot and server online ID against independent envelopes.
///
/// # Errors
///
/// Propagates an error reading either capture or encoding the expected update.
///
/// # Panics
///
/// Fails if a seat index, direction-specific identity or vehicle changes.
#[test]
fn captured_changes() -> Result<(), Error> {
    for &(request, update, action) in CHANGES {
        let expected = Change {
            vehicle: VehicleId(254),
            action,
        };
        assert_eq!(Change::decode(request)?, expected);
        assert_eq!(Change::decode_update(update)?, (expected, OnlineId(4)));
        assert_eq!(expected.encode(OnlineId(4))?, update);
        coverage::record(request);
        coverage::record(update);
    }
    assert_eq!(
        Inside::decode(INSIDE)?,
        Inside {
            vehicle: VehicleId(254),
            seat: Seat(2)
        }
    );
    coverage::record(INSIDE);
    Ok(())
}

/// Exercises framing, slot, vehicle and seat validation in both directions.
///
/// # Panics
///
/// Fails if a malformed or directionally invalid record is accepted.
#[test]
fn restricted_changes() {
    for &(request, update, action) in CHANGES {
        for end in 0..request.len() {
            assert!(Change::decode(&request[..end]).is_err());
            assert!(Change::decode_update(&update[..end]).is_err());
        }
        assert!(Change::decode(&[request, &[0]].concat()).is_err());
        assert!(Change::decode_update(&[update, &[0]].concat()).is_err());
        assert!(Change::decode(update).is_err());
        let mut bad = request.to_vec();
        bad[6] = 1;
        assert!(Change::decode(&bad).is_err());
        for invalid in [VehicleId(-1), VehicleId(i16::MAX)] {
            let mut bad = request.to_vec();
            bad[3..5].copy_from_slice(&invalid.0.to_be_bytes());
            assert!(Change::decode(&bad).is_err());
            assert!(
                Change {
                    vehicle: invalid,
                    action
                }
                .encode(OnlineId(4))
                .is_err()
            );
        }
        for invalid in [OnlineId(-1), OnlineId(1024)] {
            let mut bad = update.to_vec();
            bad[5..7].copy_from_slice(&invalid.0.to_be_bytes());
            assert!(Change::decode_update(&bad).is_err());
            assert!(
                Change {
                    vehicle: VehicleId(254),
                    action
                }
                .encode(invalid)
                .is_err()
            );
        }
        for offset in (7..request.len()).step_by(4) {
            for value in [-1_i32, 6, 256, i32::MAX] {
                let mut bad = request.to_vec();
                bad[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
                assert!(Change::decode(&bad).is_err());
            }
        }
        if matches!(action, Action::Switch { .. }) {
            let mut repeated = request.to_vec();
            repeated.copy_within(7..11, 11);
            assert!(Change::decode(&repeated).is_err());
        }
    }
    for action in [
        Action::Enter { to: Seat(6) },
        Action::Exit { from: Seat(7) },
        Action::Switch {
            from: Seat(0),
            to: Seat(6),
        },
        Action::Switch {
            from: Seat(0),
            to: Seat(0),
        },
    ] {
        assert!(
            Change {
                vehicle: VehicleId(254),
                action
            }
            .encode(OnlineId(4))
            .is_err()
        );
    }
}

/// Keeps ID 78 separate from requests with a player field or arbitrary names.
///
/// # Panics
///
/// Fails on an accepted truncation, suffix, unknown placement or bad index.
#[test]
fn restricted_placement() {
    for end in 0..INSIDE.len() {
        assert!(Inside::decode(&INSIDE[..end]).is_err());
    }
    assert!(Inside::decode(&[INSIDE, &[0]].concat()).is_err());
    assert!(Inside::decode(CHANGES[0].0).is_err());
    assert!(Change::decode(INSIDE).is_err());
    for (offset, value) in [(3, 255), (8, 6), (9, 255), (10, 7), (11, b'I'), (16, 255)] {
        let mut bad = INSIDE.to_vec();
        bad[offset] = value;
        assert!(Inside::decode(&bad).is_err());
    }
}
