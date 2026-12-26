//! Captured two-rag transfers and independently constructed transaction replies.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Actor, Container, ItemId, Packet, Phase, Source, StationPair},
};

/// Sanitized stock client request from frame 116 of the solo transfer session.
const BODY: &[u8] = include_bytes!("fixtures/equipment/station-pair.bin");

/// Checks both IDs, the repeated target and the single status field against capture.
///
/// # Panics
///
/// Fails if the single-entry codec accepts this packet or either direction drifts.
#[test]
fn station_pair_capture() {
    let request = StationPair::decode(BODY, Source::Client).unwrap();
    assert_eq!(request.action, ActionId(3));
    assert_eq!(request.actor, Actor::Primary);
    assert_eq!(request.items, [ItemId(701), ItemId(702)]);
    assert_eq!(
        request.target,
        Container::Object {
            square: [1200, 3400, 0],
            object: 2,
            index: 0
        }
    );
    assert_eq!(request.phase, Phase::Request);
    assert!(request.deposit);
    assert_eq!(request.encode().unwrap(), BODY);
    assert!(Packet::decode(BODY, Source::Client).is_err());
    coverage::record(BODY);
}

/// Checks the real reverse request from frame 75 of the successful solo pair run.
///
/// # Panics
///
/// Fails if either instance, its position in the list or the common slot changes.
#[test]
fn station_pair_withdrawal() {
    let body = include_bytes!("fixtures/equipment/station-pair-back.bin");
    let deposit = StationPair::decode(BODY, Source::Client).unwrap();
    let withdrawal = StationPair::decode(body, Source::Client).unwrap();
    assert_eq!(
        withdrawal,
        StationPair {
            action: ActionId(4),
            deposit: false,
            ..deposit
        }
    );
    assert_eq!(withdrawal.encode().unwrap(), body);
    for len in 0..body.len() {
        assert!(StationPair::decode(&body[..len], Source::Client).is_err());
    }
    coverage::record(body);
}

/// Checks source-derived replies and reverse requests without crediting a capture.
///
/// # Panics
///
/// Fails if entry order, OnlineIDs, flags or duration do not match the layout.
#[test]
fn station_pair_replies() {
    let mut request = StationPair::decode(BODY, Source::Client).unwrap();
    request.deposit = false;
    let mut withdrawal = BODY.to_vec();
    for offset in [15, 36] {
        withdrawal[offset..offset + 17].rotate_left(3);
    }
    assert_eq!(request.encode().unwrap(), withdrawal);
    for (state, phase) in [(2, Phase::Accepted(100)), (3, Phase::Done(100))] {
        let mut reply = withdrawal.clone();
        reply[4] = state;
        for offset in [6, 31, 52] {
            reply[offset] = 4;
        }
        reply[53] = 4;
        reply.extend(100_i64.to_be_bytes());
        let expected = StationPair {
            actor: Actor::Online(OnlineId(4)),
            phase,
            ..request
        };
        assert_eq!(expected.encode().unwrap(), reply);
        assert_eq!(
            StationPair::decode(&reply, Source::Server).unwrap(),
            expected
        );
        reply[52] = 5;
        assert!(StationPair::decode(&reply, Source::Server).is_err());
    }
}

/// Exercises hostile lengths, repeated identities, mixed routes and foreign owners.
///
/// # Panics
///
/// Fails if a malformed prefix, suffix or changed field passes the two-entry parser.
#[test]
fn station_pair_boundaries() {
    for len in 0..BODY.len() {
        assert!(StationPair::decode(&BODY[..len], Source::Client).is_err());
    }
    for len in [55, 62, 16_385] {
        let mut body = BODY.to_vec();
        body.resize(len, 0);
        assert!(StationPair::decode(&body, Source::Client).is_err());
    }
    for (offset, value) in [
        (3, 0),
        (4, 2),
        (6, 1),
        (7, 255),
        (10, 1),
        (10, 3),
        (11, 128),
        (17, 1),
        (35, 189),
        (36, 4),
        (38, 1),
        (39, 6),
        (43, 0),
        (48, 1),
        (50, 1),
        (52, 1),
        (53, 4),
    ] {
        let mut body = BODY.to_vec();
        body[offset] = value;
        assert!(
            StationPair::decode(&body, Source::Client).is_err(),
            "offset {offset}"
        );
    }
}
