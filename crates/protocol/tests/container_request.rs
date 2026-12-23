//! Captured corpse disclosures, stationary transfers and source-derived empty lists.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Actor, Container, ItemId, Packet, Phase, Source},
    objects::requested_container,
};

/// The first inventory disclosure uses the exact static moving object from the request.
///
/// # Errors
///
/// Propagates decoding errors for either direction.
///
/// # Panics
///
/// Fails if the target or group count differs from the sanitized pair.
#[test]
fn corpse_disclosure() -> Result<(), Box<dyn std::error::Error>> {
    let request = include_bytes!("fixtures/equipment/request-body.bin");
    let reply = include_bytes!("fixtures/equipment/add-body.bin");
    let container = requested_container(request)?;
    assert_eq!(
        container,
        Container::Body {
            square: [1200, 3400, 0],
            index: 1,
        }
    );
    assert!(matches!(
        Packet::decode(reply, Source::Server)?,
        Packet::Add { target, groups } if target == container && groups.len() == 7
    ));
    coverage::record(request);
    coverage::record(reply);
    Ok(())
}

/// Only one complete primary-slot reference to the captured corpse is accepted.
///
/// # Panics
///
/// Fails if the decoder accepts malformed framing, slot, kind, square or index.
#[test]
fn invalid_container_references() {
    let request = include_bytes!("fixtures/equipment/request-body.bin");
    for end in 0..request.len() {
        assert!(requested_container(&request[..end]).is_err());
    }
    assert!(requested_container(&[request.as_slice(), &[0]].concat()).is_err());
    for offset in [0, 2, 3, 4, 5, 6, 10, 14, 15] {
        let mut malformed = *request;
        malformed[offset] = 128;
        assert!(requested_container(&malformed).is_err());
    }
}

/// Links N7767–7795 and N7850–7889 by object endpoint, independently of
/// the item and transaction numbers reused in the sanitized files.
///
/// # Errors
///
/// Propagates an unexpected packet decoding failure.
///
/// # Panics
///
/// Fails if the two directions disagree on an object index, player
/// reference, per-operation instance or sanitized deposit duration.
#[test]
fn stationary_transfers() -> Result<(), protocol::equipment::Error> {
    let put = include_bytes!("fixtures/equipment/put.bin");
    let accepted = include_bytes!("fixtures/equipment/put-accept.bin");
    let done = include_bytes!("fixtures/equipment/put-done.bin");
    let addition = include_bytes!("fixtures/equipment/add-world.bin");
    let removal = include_bytes!("fixtures/equipment/remove.bin");
    let take = include_bytes!("fixtures/equipment/take.bin");
    let withdrawal = include_bytes!("fixtures/equipment/remove-world.bin");
    let object = Container::Object {
        square: [1200, 3400, 0],
        object: 2,
        index: 0,
    };
    let actor = Actor::Online(OnlineId(4));
    let inventory = Container::Inventory(actor);
    let local = Container::Inventory(Actor::Primary);
    let Packet::Transfer {
        action,
        item,
        actor: Actor::Primary,
        phase: Phase::Request,
        from,
        to,
    } = Packet::decode(put, Source::Client)?
    else {
        panic!("expected a primary deposit");
    };
    assert_eq!(
        (action, item, from, to),
        (ActionId(7), ItemId(700), local, object)
    );
    for (body, phase) in [(accepted, Phase::Accepted(100)), (done, Phase::Done(100))] {
        assert!(
            Packet::decode(body, Source::Server)?
                == Packet::Transfer {
                    action,
                    actor,
                    item,
                    phase,
                    from: inventory,
                    to: object,
                }
        );
    }
    let Packet::Add { target, groups } = Packet::decode(addition, Source::Server)? else {
        panic!("expected a world addition");
    };
    assert_eq!(target, object);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].item.id, item);
    assert_eq!(groups[0].item.fields.len(), 113);
    assert_eq!(groups[0].second, None);
    assert!(
        Packet::decode(removal, Source::Server)?
            == Packet::Remove {
                target: inventory,
                item
            }
    );
    let Packet::Transfer {
        item: taken,
        actor: Actor::Primary,
        phase: Phase::Request,
        from,
        to,
        ..
    } = Packet::decode(take, Source::Client)?
    else {
        panic!("expected a primary withdrawal");
    };
    assert_eq!((from, to), (object, local));
    assert!(
        Packet::decode(withdrawal, Source::Server)?
            == Packet::Remove {
                target: object,
                item: taken
            }
    );
    for body in [
        put.as_slice(),
        accepted,
        done,
        addition,
        removal,
        take,
        withdrawal,
    ] {
        coverage::record(body);
    }
    Ok(())
}

/// Checks a source-derived kind-4 request and a zero-addition reply without
/// granting fixture credit for either form.
///
/// # Errors
///
/// Propagates unexpected framing or target validation failures.
///
/// # Panics
///
/// Fails if slot, signed floor, object index, container index, direction,
/// group count or message boundaries are mishandled.
#[test]
fn stationary_disclosure() -> Result<(), Box<dyn std::error::Error>> {
    let request = [
        134, 0, 134, 0, 0, 4, 0, 0, 4, 176, 0, 0, 13, 72, 254, 1, 2, 0, 3,
    ];
    let empty = [
        134, 0, 125, 4, 0, 0, 4, 176, 0, 0, 13, 72, 254, 1, 2, 0, 3, 0, 0,
    ];
    let target = Container::Object {
        square: [1200, 3400, -2],
        object: 258,
        index: 3,
    };
    assert_eq!(requested_container(&request)?, target);
    let response = Packet::Add {
        target,
        groups: Vec::new(),
    };
    assert_eq!(response.encode()?, empty);
    assert!(Packet::decode(&empty, Source::Server)? == response);
    assert!(Packet::decode(&empty, Source::Client).is_err());
    for end in 0..request.len() {
        assert!(requested_container(&request[..end]).is_err());
        assert!(Packet::decode(&empty[..end], Source::Server).is_err());
    }
    assert!(requested_container(&[request.as_slice(), &[0]].concat()).is_err());
    assert!(Packet::decode(&[empty.as_slice(), &[0]].concat(), Source::Server).is_err());
    for (offset, value) in [
        (4, 1),
        (5, 2),
        (6, 1),
        (10, 1),
        (14, 32),
        (15, 128),
        (17, 128),
    ] {
        let mut invalid = request;
        invalid[offset] = value;
        assert!(requested_container(&invalid).is_err());
    }
    for target in [
        Container::Body {
            square: [1200, 3400, 0],
            index: 1,
        },
        Container::Inventory(Actor::Online(OnlineId(4))),
        Container::Floor([1200, 3400, 0]),
    ] {
        assert!(
            Packet::Add {
                target,
                groups: Vec::new()
            }
            .encode()
            .is_err()
        );
    }
    Ok(())
}

/// Checks both stationary queries sent before the following movement update in V.
///
/// # Errors
///
/// Propagates an unexpected packet decoding failure.
///
/// # Panics
///
/// Fails on a wrong address, slot or accepted malformed envelope.
#[test]
fn yard_requests() -> Result<(), Box<dyn std::error::Error>> {
    for (body, y) in [
        (include_bytes!("fixtures/equipment/station-v202.bin"), 2908),
        (include_bytes!("fixtures/equipment/station-v946.bin"), 2907),
    ] {
        assert_eq!(
            requested_container(body)?,
            Container::Object {
                square: [15443, y, 0],
                object: 1,
                index: 0
            }
        );
        coverage::record(body);
        for end in 0..body.len() {
            assert!(requested_container(&body[..end]).is_err());
        }
        let mut other = *body;
        other[4] = 1;
        assert!(requested_container(&other).is_err());
        assert!(requested_container(&[body.as_slice(), &[0]].concat()).is_err());
    }
    Ok(())
}
