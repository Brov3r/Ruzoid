//! Four-seat CarNormal projections and isolated ID 70 fields from the drive.

mod coverage;

use protocol::{
    connected::OnlineId,
    objects::VehicleId,
    reference::{
        Direction::{Client, Server},
        decode, encode,
    },
    vehicles::{
        doors::Panel,
        seats::Seat,
        updates::{Authority, Door, Engine, EngineState, Update},
    },
};

/// Checks a complete sanitized `sample` against independently supplied `update` fields.
///
/// # Panics
///
/// Fails on any byte difference, a framing mismatch or an accepted wrong direction.
fn captured(update: Update, sample: &[u8]) {
    assert_eq!(update.encode().unwrap(), sample);
    let fields = decode(sample, Server).unwrap();
    assert_eq!(encode(70, Server, &fields).unwrap(), sample);
    coverage::record(sample);
    assert!(decode(sample, Client).is_err());
    for end in 0..sample.len() {
        assert!(decode(&sample[..end], Server).is_err());
    }
    let mut extended = sample.to_vec();
    extended.push(255);
    assert!(decode(&extended, Server).is_err());
}

/// Verifies panel flags and part indices against the observed single-door layout.
///
/// # Panics
///
/// Fails if any other byte changes, the reference decoder rejects a panel,
/// or an invalid ID, position or additional selection is silently accepted.
#[test]
fn hood_and_trunk_deltas() {
    let base = Update::new(VehicleId(254), [10_730.5, 10_630.87, 0.33306]);
    for (panel, part) in [(Panel::Hood, 11), (Panel::Trunk, 0)] {
        for (open, sample) in [
            (true, include_bytes!("fixtures/vehicles/rear-open.bin")),
            (false, include_bytes!("fixtures/vehicles/rear-closed.bin")),
        ] {
            let mut expected = *sample;
            expected[24] = part;
            let body = base.encode_panel(panel, open).unwrap();
            assert_eq!(body, expected);
            assert!(decode(&body, Server).is_ok());
        }
        for invalid in [
            Update {
                vehicle: VehicleId(i16::MAX),
                ..base
            },
            Update {
                position: [1., f32::NAN, 1.],
                ..base
            },
            Update {
                passengers: Some([None; 4]),
                ..base
            },
            Update {
                door: Some(Door {
                    seat: Seat(0),
                    open: false,
                }),
                ..base
            },
            Update {
                authority: Some(Authority::Server),
                ..base
            },
            Update {
                engine: Some(Engine {
                    state: EngineState::Idle,
                    quality: 100,
                    loudness: 32,
                    power: 4000,
                }),
                ..base
            },
        ] {
            assert!(invalid.encode_panel(panel, true).is_err());
        }
    }
}

/// Projects an intact trunk lock onto the captured door-only update.
///
/// # Panics
///
/// Fails on a change outside the part and lock bytes, or if an invalid
/// vehicle or unrelated passenger change is accepted.
#[test]
fn closed_trunk_lock_delta() {
    let update = Update::new(VehicleId(254), [10_730.5, 10_630.87, 0.33306]);
    for locked in [true, false] {
        let mut expected = *include_bytes!("fixtures/vehicles/rear-closed.bin");
        expected[24] = 0;
        expected[28] = u8::from(locked);
        let body = update.encode_trunk_lock(locked).unwrap();
        assert_eq!(body, expected);
        assert!(decode(&body, Server).is_ok());
        for invalid in [
            Update {
                vehicle: VehicleId(i16::MAX),
                ..update
            },
            Update {
                position: [1., 1., f32::NAN],
                ..update
            },
            Update {
                passengers: Some([None; 4]),
                ..update
            },
        ] {
            assert!(invalid.encode_trunk_lock(locked).is_err());
        }
    }
}

/// Compares vacant and occupied slots and both observed door indices.
///
/// # Panics
///
/// Fails if the four-seat placement or either door length and marker changes.
#[test]
fn seats_and_doors() {
    let mut update = Update::new(VehicleId(254), [10_730.5, 10_630.87, 0.33306]);
    update.passengers = Some([None; 4]);
    captured(update, include_bytes!("fixtures/vehicles/passengers.bin"));
    update.passengers = Some([None, None, Some(OnlineId(4)), None]);
    captured(
        update,
        include_bytes!("fixtures/vehicles/passenger-rear.bin"),
    );
    update.passengers = None;
    for (open, sample) in [
        (true, include_bytes!("fixtures/vehicles/rear-open.bin")),
        (false, include_bytes!("fixtures/vehicles/rear-closed.bin")),
    ] {
        update.door = Some(Door {
            seat: Seat(2),
            open,
        });
        captured(update, sample);
    }
    let mut front = Update::new(VehicleId(217), [10_605.87, 10_409.5, 0.33306]);
    front.door = Some(Door {
        seat: Seat(0),
        open: true,
    });
    front.passengers = Some([Some(OnlineId(4)), None, None, None]);
    captured(front, include_bytes!("fixtures/vehicles/door-driver.bin"));
}

/// Compares isolated control messages and a release carrying four vacancies.
///
/// # Panics
///
/// Fails on a wrong authority mode, player ID, signed sentinel or block order.
#[test]
fn control_transfers() {
    let mut control = Update::new(VehicleId(222), [11_277.551, 6625.367, 0.31373572]);
    control.authority = Some(Authority::Server);
    captured(
        control,
        include_bytes!("fixtures/vehicles/control-server.bin"),
    );
    control.authority = Some(Authority::Driver(OnlineId(4)));
    captured(
        control,
        include_bytes!("fixtures/vehicles/control-driver.bin"),
    );
    let mut release = Update::new(VehicleId(225), [11_823.5, 6941.92, 0.36309]);
    release.authority = Some(Authority::Server);
    release.passengers = Some([None; 4]);
    captured(
        release,
        include_bytes!("fixtures/vehicles/control-vacant.bin"),
    );
}

/// Compares the drive vehicle's engine features during manual shutdown and restart.
///
/// # Panics
///
/// Fails if state ordinals, features or the conditional shutdown reason differ.
#[test]
fn engine_phases() {
    let mut update = Update::new(VehicleId(222), [11_277.552, 6625.3726, 0.31261566]);
    let engine = Engine {
        state: EngineState::TurnedOff,
        quality: 100,
        loudness: 72,
        power: 4800,
    };
    update.engine = Some(engine);
    captured(
        update,
        include_bytes!("fixtures/vehicles/trip-engine-down.bin"),
    );
    update.position = [11_277.552, 6625.374, 0.31268808];
    for (state, sample) in [
        (
            EngineState::Idle,
            include_bytes!("fixtures/vehicles/trip-engine-idle.bin"),
        ),
        (
            EngineState::Starting,
            include_bytes!("fixtures/vehicles/trip-engine-start.bin"),
        ),
        (
            EngineState::StartingSuccess,
            include_bytes!("fixtures/vehicles/trip-engine-success.bin"),
        ),
        (
            EngineState::Running,
            include_bytes!("fixtures/vehicles/trip-engine-running.bin"),
        ),
    ] {
        update.engine = Some(Engine { state, ..engine });
        captured(update, sample);
    }
}

/// Checks source-derived door and authority ordering on a four-seat model.
///
/// # Panics
///
/// Fails if a door index disagrees with the full save or a block overlaps its neighbor.
#[test]
fn combined_with_all_four_doors() {
    let saved = include_bytes!("fixtures/vehicles/car-normal.bin");
    let mut update = Update::new(VehicleId(5), [1.0, 2.0, 0.33306]);
    update.authority = Some(Authority::Driver(OnlineId(0)));
    update.passengers = Some([0, 1, 2, 1023].map(|id| Some(OnlineId(id))));
    for (seat, part, offset, name) in [
        (0, 19, 2873, "DoorFrontLeft"),
        (1, 20, 2944, "DoorFrontRight"),
        (2, 21, 3017, "DoorRearLeft"),
        (3, 22, 3088, "DoorRearRight"),
    ] {
        assert!(saved[offset..].starts_with(name.as_bytes()));
        update.door = Some(Door {
            seat: Seat(seat),
            open: true,
        });
        let body = update.encode().unwrap();
        assert_eq!(&body[17..21], &[0x62, 0, 0, 24]);
        assert_eq!(&body[21..31], &[1, 0, 6, part, 0, 3, 1, 0, 0, 255]);
        assert_eq!(&body[31..37], &[0, 0, 0, 3, 0, 0]);
        assert_eq!(&body[37..], &[0, 0, 0, 1, 0, 2, 3, 255, 255]);
        assert!(decode(&body, Server).is_ok());
    }
    update.door = None;
    let body = update.encode().unwrap();
    assert_eq!(&body[17..21], &[0x60, 0, 0, 14]);
    assert!(decode(&body, Server).is_ok());
}

/// Rejects invalid public values and combinations before issuing a message.
///
/// # Panics
///
/// Fails if invalid geometry, seat bindings, engine data or IDs reach the wire.
#[test]
fn reject_inconsistent_state() {
    let empty = Update::new(VehicleId(12), [100.0, 200.0, 0.33306]);
    assert!(empty.encode().is_err());
    let vacant = Update {
        passengers: Some([None; 4]),
        ..empty
    };
    for vehicle in [VehicleId(-1), VehicleId(i16::MAX)] {
        assert!(Update { vehicle, ..vacant }.encode().is_err());
    }
    for position in [
        [-1.0, 0.0, 0.0],
        [1.0, 65536.0, 0.0],
        [f32::NAN, 1.0, 0.0],
        [1.0, 2.0, f32::INFINITY],
    ] {
        assert!(Update { position, ..vacant }.encode().is_err());
    }
    for id in [OnlineId(-1), OnlineId(1024)] {
        assert!(
            Update {
                authority: Some(Authority::Driver(id)),
                ..empty
            }
            .encode()
            .is_err()
        );
        assert!(
            Update {
                passengers: Some([None, Some(id), None, None]),
                ..empty
            }
            .encode()
            .is_err()
        );
    }
    let driver = OnlineId(42);
    let authority = Some(Authority::Driver(driver));
    let occupied = Some(driver);
    for seats in [
        [occupied, None, None, occupied],
        [None, occupied, None, None],
        [None; 4],
    ] {
        assert!(
            Update {
                authority,
                passengers: Some(seats),
                ..empty
            }
            .encode()
            .is_err()
        );
    }
    for seat in [Seat(4), Seat(u8::MAX)] {
        let door = Some(Door { seat, open: false });
        assert!(Update { door, ..vacant }.encode().is_err());
    }
    let door = Some(Door {
        seat: Seat(0),
        open: true,
    });
    assert!(
        Update {
            door,
            authority,
            ..empty
        }
        .encode()
        .is_err()
    );
    let valid = Engine {
        state: EngineState::Running,
        quality: 100,
        loudness: 32,
        power: 4000,
    };
    assert!(
        Update {
            engine: Some(valid),
            ..vacant
        }
        .encode()
        .is_err()
    );
    for engine in [
        Engine {
            quality: -1,
            ..valid
        },
        Engine {
            quality: 101,
            ..valid
        },
        Engine { power: -1, ..valid },
        Engine {
            loudness: -1,
            ..valid
        },
    ] {
        assert!(
            Update {
                engine: Some(engine),
                ..empty
            }
            .encode()
            .is_err()
        );
    }
}
