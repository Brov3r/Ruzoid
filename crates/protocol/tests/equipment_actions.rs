//! Captured primary-player equipment and inventory-to-floor exchanges.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{
        ActionId, Actor, Container, Error, ItemId, Packet, Phase, Source, Unequip, Wear,
        reject_action,
    },
};

/// Complete, sanitized request for the second online character.
const REQUEST: &[u8] = include_bytes!("fixtures/equipment/unequip.bin");

/// Verifies the U1043 server rejection and its identity limits.
///
/// # Errors
///
/// Propagates failure to build a valid timed rejection.
///
/// # Panics
///
/// Fails if a rejection has the wrong state, actor or payload length.
#[test]
fn reject_timed_action() -> Result<(), Error> {
    let rejected = include_bytes!("fixtures/equipment/rejected.bin");
    assert_eq!(&reject_action(ActionId(9), OnlineId(4))?, rejected);
    coverage::record(rejected);
    assert!(reject_action(ActionId(0), OnlineId(4)).is_err());
    for outside in [-1, 1024] {
        assert!(reject_action(ActionId(9), OnlineId(outside)).is_err());
    }
    Ok(())
}

/// Verifies T731 and the exact boundary of its two typed arguments.
///
/// # Errors
///
/// Propagates an unexpected decode or encode failure.
///
/// # Panics
///
/// Fails if the wearer, instance, fixed fields or complete request size are misread.
#[test]
fn wear_owned_garment() -> Result<(), Error> {
    let body = include_bytes!("fixtures/equipment/wear.bin");
    let player = OnlineId(4);
    let request = Wear::decode(body, player)?;
    assert_eq!(request.action, ActionId(9));
    assert_eq!(request.item, ItemId(700));
    assert_eq!(Packet::decode(body, Source::Client)?.encode()?, body);
    coverage::record(body);
    assert!(Wear::decode(body, OnlineId(0)).is_err());
    for offset in 0..body.len() {
        assert!(Wear::decode(&body[..offset], player).is_err());
        if offset != 3 && offset < 56 {
            let mut invalid = *body;
            invalid[offset] ^= 1;
            assert!(Wear::decode(&invalid, player).is_err(), "offset {offset}");
        }
    }
    let mut invalid = *body;
    invalid[56..60].copy_from_slice(&(-1_i32).to_be_bytes());
    assert!(Wear::decode(&invalid, player).is_err());
    assert!(Wear::decode(&[body.as_slice(), &[0]].concat(), player).is_err());
    Ok(())
}

/// Rejects the reserved action reference on client requests, stops and server replies.
///
/// # Panics
///
/// Fails if the fourth byte of a complete action envelope can identify action zero.
#[test]
fn zero_action_reference_is_reserved() {
    for (source, fixture) in [
        (Source::Client, REQUEST),
        (
            Source::Client,
            include_bytes!("fixtures/equipment/drop.bin"),
        ),
        (
            Source::Server,
            include_bytes!("fixtures/equipment/drop-accept.bin"),
        ),
        (
            Source::Server,
            include_bytes!("fixtures/equipment/drop-done.bin"),
        ),
        (
            Source::Client,
            include_bytes!("fixtures/equipment/cancel.bin"),
        ),
        (
            Source::Server,
            include_bytes!("fixtures/equipment/accepted.bin"),
        ),
        (
            Source::Server,
            include_bytes!("fixtures/equipment/done.bin"),
        ),
    ] {
        let mut invalid = fixture.to_vec();
        invalid[3] = 0;
        assert!(Packet::decode(&invalid, source).is_err());
    }
}

/// Verifies the two identity domains and subsequent cancellation.
///
/// # Errors
///
/// Propagates an unexpected decode or encode failure.
///
/// # Panics
///
/// Fails on a mismatched reference, item, character, cancellation or byte layout.
#[test]
fn unequip_and_cancel() -> Result<(), Error> {
    let request = Unequip::decode(REQUEST, OnlineId(4))?;
    assert_eq!(request.action, ActionId(8));
    assert_eq!(request.item, ItemId(700));
    assert_eq!(Packet::decode(REQUEST, Source::Client)?.encode()?, REQUEST);
    coverage::record(REQUEST);
    let cancel = include_bytes!("fixtures/equipment/unequip-cancel.bin");
    assert_eq!(Packet::Cancel(request.action).encode()?.as_slice(), cancel);
    coverage::record(cancel);
    Ok(())
}

/// Rejects invalid senders and every alteration outside variable references.
///
/// # Panics
///
/// Fails on acceptance of a changed fixed field, missing data or extra bytes.
#[test]
fn unequip_requires_exact_ownership_and_arguments() {
    let player = OnlineId(4);
    for end in 0..REQUEST.len() {
        assert!(Unequip::decode(&REQUEST[..end], player).is_err());
    }
    assert!(Unequip::decode(&[REQUEST, &[0]].concat(), player).is_err());
    assert!(Unequip::decode(REQUEST, OnlineId(0)).is_err());
    for offset in 0..REQUEST.len() {
        if offset == 3 || (57..61).contains(&offset) {
            continue;
        }
        let mut body = REQUEST.to_vec();
        body[offset] ^= 1;
        assert!(Unequip::decode(&body, player).is_err(), "offset {offset}");
    }
    let mut invalid = REQUEST.to_vec();
    invalid[3] = 0;
    assert!(Unequip::decode(&invalid, player).is_err());
    let mut invalid = REQUEST.to_vec();
    invalid[57..61].copy_from_slice(&(-1_i32).to_be_bytes());
    assert!(Unequip::decode(&invalid, player).is_err());
    for id in [-1, 1024] {
        let mut invalid = REQUEST.to_vec();
        let outside = OnlineId(id);
        invalid[43..45].copy_from_slice(&outside.0.to_be_bytes());
        assert!(Unequip::decode(&invalid, outside).is_err());
    }
}

/// Checks the inventory and floor identities in both transfer result phases.
///
/// # Errors
///
/// Propagates malformed input or failure to serialize a valid response.
///
/// # Panics
///
/// Fails if the accepted item, destination or duration changes on completion.
#[test]
fn floor_transfer_replies() -> Result<(), Error> {
    let Packet::Transfer {
        actor: Actor::Primary,
        action,
        item,
        phase: Phase::Request,
        from: Container::Inventory(Actor::Primary),
        to: destination @ Container::Floor([1200, 3400, 0]),
    } = Packet::decode(
        include_bytes!("fixtures/equipment/drop.bin"),
        Source::Client,
    )?
    else {
        panic!("expected a drop from the primary inventory")
    };
    let owner = Actor::Online(OnlineId(4));
    for (phase, fixture) in [
        (
            Phase::Accepted(100),
            include_bytes!("fixtures/equipment/drop-accept.bin"),
        ),
        (
            Phase::Done(100),
            include_bytes!("fixtures/equipment/drop-done.bin"),
        ),
    ] {
        let response = Packet::Transfer {
            action,
            actor: owner,
            item,
            phase,
            from: Container::Inventory(owner),
            to: destination,
        };
        assert_eq!(response.encode()?.as_slice(), fixture);
        assert!(Packet::decode(fixture, Source::Server)? == response);
        coverage::record(fixture);
    }
    Ok(())
}
