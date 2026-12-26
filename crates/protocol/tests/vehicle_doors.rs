//! Recorded vehicle door actions and ordered ID 122 responses.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{self, ActionId, Packet, Source, reject_action},
    login::Error,
    objects::VehicleId,
    vehicles::{
        doors::{
            LeftDoor, LockRequest, LockTarget, Operation, Panel, PanelRequest, PassengerRequest,
            Request,
        },
        seats::Seat,
    },
};

/// Request, reference, expected operation and offset of the OnlineID.
const REQUESTS: &[(&[u8], u8, Operation, usize)] = &[
    (
        include_bytes!("fixtures/vehicles/door-unlock.bin"),
        155,
        Operation::UnlockTrunk,
        47,
    ),
    (
        include_bytes!("fixtures/vehicles/door-open-rear.bin"),
        157,
        Operation::Open(LeftDoor::Rear),
        45,
    ),
    (
        include_bytes!("fixtures/vehicles/door-close-rear.bin"),
        158,
        Operation::Close(LeftDoor::Rear),
        46,
    ),
    (
        include_bytes!("fixtures/vehicles/door-open-front.bin"),
        162,
        Operation::Open(LeftDoor::Front),
        45,
    ),
    (
        include_bytes!("fixtures/vehicles/door-close-front.bin"),
        163,
        Operation::Close(LeftDoor::Front),
        46,
    ),
];

/// Checks the five observed action and part combinations.
///
/// # Errors
///
/// Propagates an unexpected failure to decode a complete request.
///
/// # Panics
///
/// Fails if a reference, actor, vehicle or part differs from the capture.
#[test]
fn captured_door_requests() -> Result<(), Error> {
    for &(body, reference, operation, _) in REQUESTS {
        assert_eq!(
            Request::decode(body)?,
            Request {
                action: ActionId(reference),
                actor: OnlineId(4),
                vehicle: VehicleId(254),
                operation,
            }
        );
        coverage::record(body);
    }
    Ok(())
}

/// Checks both observed panel requests and the corresponding close operations.
///
/// # Errors
///
/// Propagates mismatches in framing or supported arguments.
///
/// # Panics
///
/// Fails if an actor, reference, vehicle, target or operation is misidentified,
/// or malformed arguments and non-panel actions pass.
#[test]
fn hood_and_trunk_requests() -> Result<(), Error> {
    let close = include_bytes!("fixtures/vehicles/door-close-front.bin");
    for (body, panel, reference) in [
        (
            include_bytes!("fixtures/vehicles/door-open-hood.bin").as_slice(),
            Panel::Hood,
            11,
        ),
        (
            include_bytes!("fixtures/vehicles/door-open-trunk.bin").as_slice(),
            Panel::Trunk,
            13,
        ),
    ] {
        let expected = PanelRequest {
            action: ActionId(reference),
            actor: OnlineId(0),
            vehicle: VehicleId(1),
            panel,
            open: true,
        };
        assert_eq!(PanelRequest::decode(body)?, expected);
        assert!(PassengerRequest::decode(body).is_err());
        assert!(Request::decode(body).is_err());
        coverage::record(body);

        // Change just the UTF action type to the captured close constructor.
        let closing = [&body[..7], &close[7..27], &body[26..]].concat();
        assert_eq!(
            PanelRequest::decode(&closing)?,
            PanelRequest {
                open: false,
                ..expected
            }
        );
        for end in 0..body.len() {
            assert!(PanelRequest::decode(&body[..end]).is_err());
        }
        assert!(PanelRequest::decode(&[body, &[0]].concat()).is_err());
        for (offset, value) in [
            (3, 0),
            (6, 1),
            (45, 4),
            (47, 1),
            (60, 2),
            (70, 2),
            (73, b'X'),
        ] {
            let mut bad = body.to_vec();
            bad[offset] = value;
            assert!(PanelRequest::decode(&bad).is_err(), "offset {offset}");
        }
    }
    for &(body, ..) in REQUESTS {
        assert!(PanelRequest::decode(body).is_err());
    }
    Ok(())
}

/// Verifies both captured closures independently of the synthetic panel cases.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete request.
///
/// # Panics
///
/// Fails on an incorrect part, actor, vehicle or reference, or action confusion.
#[test]
fn captured_panel_closures() -> Result<(), Error> {
    for (body, panel, reference) in [
        (
            include_bytes!("fixtures/vehicles/door-close-hood.bin").as_slice(),
            Panel::Hood,
            62,
        ),
        (
            include_bytes!("fixtures/vehicles/door-close-trunk.bin").as_slice(),
            Panel::Trunk,
            64,
        ),
    ] {
        assert_eq!(
            PanelRequest::decode(body)?,
            PanelRequest {
                action: ActionId(reference),
                actor: OnlineId(0),
                vehicle: VehicleId(1),
                panel,
                open: false,
            }
        );
        assert!(LockRequest::decode(body).is_err());
        assert!(PassengerRequest::decode(body).is_err());
        for end in 0..body.len() {
            assert!(PanelRequest::decode(&body[..end]).is_err());
        }
        assert!(PanelRequest::decode(&[body, &[0]].concat()).is_err());
        coverage::record(body);
    }
    Ok(())
}

/// Checks the two-argument lock and unlock requests for the trunk.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete request.
///
/// # Panics
///
/// Fails on incorrect identity, direction, shape, reference or target validation.
#[test]
fn captured_trunk_locks() -> Result<(), Error> {
    for (body, reference, actor, vehicle, locked) in [
        (
            include_bytes!("fixtures/vehicles/door-lock.bin").as_slice(),
            69,
            0,
            1,
            true,
        ),
        (
            include_bytes!("fixtures/vehicles/door-unlock.bin").as_slice(),
            155,
            4,
            254,
            false,
        ),
    ] {
        assert_eq!(
            LockRequest::decode(body)?,
            LockRequest {
                action: ActionId(reference),
                actor: OnlineId(actor),
                vehicle: VehicleId(vehicle),
                target: LockTarget::Trunk,
                locked,
            }
        );
        assert!(PanelRequest::decode(body).is_err());
        assert!(PassengerRequest::decode(body).is_err());
        coverage::record(body);
        for end in 0..body.len() {
            assert!(LockRequest::decode(&body[..end]).is_err());
        }
        assert!(LockRequest::decode(&[body, &[0]].concat()).is_err());
        let shift = usize::from(!locked) * 2;
        for (offset, value) in [
            (3, 0),
            (4, 2),
            (6, 1),
            (10, 0),
            (31 + shift, 3),
            (44 + shift, 7),
            (45 + shift, 4),
            (47 + shift, 1),
            (55 + shift, 12),
            (56 + shift, 255),
            (60 + shift, b'X'),
        ] {
            let mut bad = body.to_vec();
            bad[offset] = value;
            assert!(LockRequest::decode(&bad).is_err(), "offset {offset}");
        }
        let mut reserved = body.to_vec();
        reserved[56 + shift..58 + shift].copy_from_slice(&i16::MAX.to_be_bytes());
        assert!(LockRequest::decode(&reserved).is_err());
        for name in ["EngineDoor", "DoorFrontLeft", "TruckBed"] {
            let mut other = body[..58 + shift].to_vec();
            other.extend(u16::try_from(name.len()).unwrap().to_be_bytes());
            other.extend(name.as_bytes());
            assert!(LockRequest::decode(&other).is_err());
        }
    }
    for &(body, _, operation, _) in REQUESTS {
        if operation != Operation::UnlockTrunk {
            assert!(LockRequest::decode(body).is_err());
        }
    }
    Ok(())
}

/// Checks both observed left doors and the corresponding right-side script IDs.
///
/// # Errors
///
/// Propagates an unexpected failure to decode a supported passenger door.
///
/// # Panics
///
/// Fails if a seat, direction or identity changes, or an invalid request passes.
#[test]
fn car_normal_passenger_doors() -> Result<(), Error> {
    for &(body, reference, operation, _) in REQUESTS {
        let (door, open) = match operation {
            Operation::Open(door) => (door, true),
            Operation::Close(door) => (door, false),
            Operation::UnlockTrunk => {
                assert!(PassengerRequest::decode(body).is_err());
                continue;
            }
        };
        let (left, right_name) = match door {
            LeftDoor::Front => (0, "DoorFrontRight"),
            LeftDoor::Rear => (2, "DoorRearRight"),
        };
        let request = PassengerRequest {
            action: ActionId(reference),
            actor: OnlineId(4),
            vehicle: VehicleId(254),
            seat: Seat(left),
            open,
        };
        assert_eq!(PassengerRequest::decode(body)?, request);
        let mut right = body[..body.len() - right_name.len() - 1].to_vec();
        right.extend_from_slice(&u16::try_from(right_name.len()).unwrap().to_be_bytes());
        right.extend_from_slice(right_name.as_bytes());
        assert_eq!(
            PassengerRequest::decode(&right)?,
            PassengerRequest {
                seat: Seat(left + 1),
                ..request
            }
        );
        assert!(Request::decode(&right).is_err());
        for end in 0..right.len() {
            assert!(PassengerRequest::decode(&right[..end]).is_err());
        }
        right.push(0);
        assert!(PassengerRequest::decode(&right).is_err());
    }
    Ok(())
}

/// Verifies Accept in milliseconds and the distinction between Done and Reject.
///
/// # Errors
///
/// Propagates failures in the existing result reader or response writers.
///
/// # Panics
///
/// Fails on an incorrect duration, player, action reference or terminal state.
#[test]
fn captured_door_replies() -> Result<(), equipment::Error> {
    for (body, reference, duration) in [
        (
            include_bytes!("fixtures/vehicles/door-unlock-accept.bin").as_slice(),
            155,
            Some(20),
        ),
        (
            include_bytes!("fixtures/vehicles/door-open-accept.bin").as_slice(),
            157,
            Some(0),
        ),
        (
            include_bytes!("fixtures/vehicles/door-open-done.bin").as_slice(),
            157,
            None,
        ),
        (
            include_bytes!("fixtures/vehicles/door-close-accept.bin").as_slice(),
            158,
            Some(0),
        ),
        (
            include_bytes!("fixtures/vehicles/door-close-done.bin").as_slice(),
            158,
            None,
        ),
    ] {
        let expected = Packet::TimedResult {
            action: ActionId(reference),
            player: OnlineId(4),
            duration,
        };
        assert!(Packet::decode(body, Source::Server)? == expected);
        assert_eq!(expected.encode()?, body);
        assert!(Request::decode(body).is_err());
        coverage::record(body);
    }
    let refused = include_bytes!("fixtures/vehicles/door-unlock-reject.bin");
    assert_eq!(&reject_action(ActionId(155), OnlineId(4))?, refused);
    assert!(Request::decode(refused).is_err());
    coverage::record(refused);
    Ok(())
}

/// Rejects invalid framing, actor fields, vehicle substitution and unknown parts.
///
/// # Panics
///
/// Fails on acceptance of a corrupted, truncated or padded client request.
#[test]
fn restricted_door_arguments() {
    for &(body, _, operation, actor) in REQUESTS {
        for end in 0..body.len() {
            assert!(Request::decode(&body[..end]).is_err());
        }
        assert!(Request::decode(&[body, &[0]].concat()).is_err());
        for (offset, value) in [
            (3, 0),
            (4, 2),
            (6, 1),
            (actor - 1, 7),
            (actor, 4),
            (actor + 2, 1),
            (actor + 2, 255),
            (body.len() - 1, b'X'),
        ] {
            let mut bad = body.to_vec();
            bad[offset] = value;
            assert!(Request::decode(&bad).is_err(), "offset {offset}");
            assert!(PassengerRequest::decode(&bad).is_err(), "offset {offset}");
        }
        let part = if operation == Operation::UnlockTrunk {
            57
        } else {
            let mut substituted = body.to_vec();
            substituted[actor + 15] = 253;
            assert!(Request::decode(&substituted).is_err());
            assert!(PassengerRequest::decode(&substituted).is_err());
            actor + 23
        };
        for (offset, value) in [(part, 12), (part + 1, 255), (part + 2, 255)] {
            let mut bad = body.to_vec();
            bad[offset] = value;
            if offset == part + 2 && operation == Operation::UnlockTrunk {
                bad[part + 1] = 127;
            }
            assert!(Request::decode(&bad).is_err());
        }
    }
}
