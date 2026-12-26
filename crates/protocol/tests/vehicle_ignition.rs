//! Captured shutdown and start requests and their timed replies on channel one.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Packet, Source},
    vehicles::ignition::{Operation, Request},
};

/// Requests from the same driver with the action reference and operation.
const REQUESTS: &[(&[u8], u8, Operation)] = &[
    (
        include_bytes!("fixtures/vehicles/engine-off.bin"),
        199,
        Operation::ShutOff,
    ),
    (
        include_bytes!("fixtures/vehicles/engine-start.bin"),
        200,
        Operation::Start,
    ),
];

/// Checks the driver identity, action reference and independent generic encoding.
///
/// # Panics
///
/// Fails if either reader disagrees with a complete sanitized request.
#[test]
fn driver_actions() {
    for &(body, reference, operation) in REQUESTS {
        let expected = Request {
            action: ActionId(reference),
            actor: OnlineId(4),
            operation,
        };
        assert_eq!(Request::decode(body).unwrap(), expected);
        let packet = Packet::decode(body, Source::Client).unwrap();
        assert!(
            matches!(packet, Packet::TimedRequest { action, name: "", .. } if action == expected.action)
        );
        assert_eq!(packet.encode().unwrap(), body);
        assert!(Packet::decode(body, Source::Server).is_err());
        coverage::record(body);
    }
}

/// Checks zero-duration acceptance followed by a terminal response for each action.
///
/// # Panics
///
/// Fails on an altered player ID, reference, duration or direction.
#[test]
fn accepted_and_done() {
    for (reference, accept, done) in [
        (
            199,
            include_bytes!("fixtures/vehicles/engine-off-accept.bin"),
            include_bytes!("fixtures/vehicles/engine-off-done.bin"),
        ),
        (
            200,
            include_bytes!("fixtures/vehicles/engine-start-accept.bin"),
            include_bytes!("fixtures/vehicles/engine-start-done.bin"),
        ),
    ] {
        for (body, duration) in [(accept.as_slice(), Some(0)), (done.as_slice(), None)] {
            let result = Packet::TimedResult {
                action: ActionId(reference),
                player: OnlineId(4),
                duration,
            };
            assert!(Packet::decode(body, Source::Server).unwrap() == result);
            assert_eq!(result.encode().unwrap(), body);
            assert!(Request::decode(body).is_err());
            coverage::record(body);
        }
    }
}

/// Rejects an altered slot, table, action type, identity or envelope boundary.
///
/// # Panics
///
/// Fails if a malformed message can request an engine action.
#[test]
fn exact_primary_character_only() {
    for &(body, _, _) in REQUESTS {
        for end in 0..body.len() {
            assert!(Request::decode(&body[..end]).is_err());
        }
        assert!(Request::decode(&[body, &[0]].concat()).is_err());
        let actor = body.len() - 3;
        for (offset, value) in [
            (2, 121),
            (3, 0),
            (4, 2),
            (5, 1),
            (6, 1),
            (8, 255),
            (9, b'X'),
            (actor - 18, 1),
            (actor - 14, 2),
            (actor - 13, 2),
            (actor - 10, b'X'),
            (actor - 1, 12),
            (actor, 4),
            (actor + 2, 1),
            (actor + 2, 255),
        ] {
            let mut changed = body.to_vec();
            changed[offset] = value;
            assert!(Request::decode(&changed).is_err(), "offset {offset}");
        }
        let mut extra = body.to_vec();
        extra[actor - 14] = 2;
        extra.extend(&body[actor - 13..]);
        assert!(Request::decode(&extra).is_err());
    }
}

/// Checks the stock driving command and rejects every field change and prefix.
///
/// # Panics
///
/// Fails on any accepted field change, prefix, suffix or missing valid command.
#[test]
fn keyboard_start_is_a_single_exact_command() {
    use protocol::vehicles::ignition::start_command;
    let command = include_bytes!("fixtures/vehicles/start-engine-command.bin");
    assert_eq!(
        command,
        b"\x86\x00\xc6\x00\x00\x07vehicle\x00\x0bstartEngine\x00"
    );
    assert!(start_command(command));
    coverage::record(command);
    for n in 0..command.len() {
        assert!(!start_command(&command[..n]));
        let mut wrong = *command;
        wrong[n] ^= 1;
        assert!(!start_command(&wrong));
    }
    let mut extended = command.to_vec();
    extended.push(0);
    assert!(!start_command(&extended));
}
