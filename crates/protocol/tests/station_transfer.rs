//! Captured direct moves from a carried bag and a floor object into stationary storage.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Container, ItemId, Phase},
    objects::{BagRoute, BagTransfer, Pickup, Square, StationPeer, StationTransfer},
};

/// Sanitized V236 direct bag deposit.
const BAG: &[u8] = include_bytes!("fixtures/equipment/bag-station.bin");
/// Sanitized V386 whole floor item deposit.
const FLOOR: &[u8] = include_bytes!("fixtures/equipment/floor-station.bin");

/// Verifies both stock requests and the source-derived reply endpoints.
///
/// # Errors
///
/// Propagates valid request or reply codec errors.
///
/// # Panics
///
/// Fails on a wrong reference, item, endpoint, player or source reset.
#[test]
fn captured_deposits() -> Result<(), protocol::login::Error> {
    for (body, expected) in [
        (
            BAG,
            StationPeer::Bag(BagTransfer {
                action: ActionId(9),
                item: ItemId(700),
                bag: ItemId(701),
                route: BagRoute::Retrieve,
            }),
        ),
        (
            FLOOR,
            StationPeer::Floor(Pickup {
                action: ActionId(12),
                item: ItemId(702),
                square: Square {
                    x: 1200,
                    y: 3401,
                    z: 0,
                },
            }),
        ),
    ] {
        let request = StationTransfer::decode(body)?;
        assert_eq!(request.peer(), expected);
        assert_eq!(
            request.slot(),
            Container::Object {
                square: [1200, 3400, 0],
                object: 1,
                index: 0
            }
        );
        coverage::record(body);
        let mut reply = body.to_vec();
        reply[4] = 2;
        reply[6] = 4;
        if body == BAG {
            reply[17] = 4;
        }
        *reply.last_mut().unwrap() = 4;
        reply.extend(1000_i64.to_be_bytes());
        assert_eq!(request.reply(OnlineId(4), Phase::Accepted(1000))?, reply);
        reply[4] = 3;
        if body == FLOOR {
            reply.splice(15..29, [0]);
        }
        assert_eq!(request.reply(OnlineId(4), Phase::Done(1000))?, reply);
    }
    Ok(())
}

/// A reversed bag transfer retains the object source through Done.
///
/// # Errors
///
/// Propagates codec failures on this source-derived case.
///
/// # Panics
///
/// Fails on an incorrect direction or actor projection.
#[test]
fn bag_retrieval() -> Result<(), protocol::login::Error> {
    let mut body = BAG.to_vec();
    body[15..36].rotate_left(7);
    let request = StationTransfer::decode(&body)?;
    assert!(matches!(
        request.peer(),
        StationPeer::Bag(BagTransfer {
            route: BagRoute::Store,
            bag: ItemId(701),
            ..
        })
    ));
    body[4] = 3;
    body[6] = 4;
    body[31] = 4;
    body[36] = 4;
    body.extend(800_i64.to_be_bytes());
    assert_eq!(request.reply(OnlineId(4), Phase::Done(800))?, body);
    Ok(())
}

/// Rejects invalid framing, ownership, instances, locations and options.
///
/// # Panics
///
/// Fails if a malformed request is accepted.
#[test]
fn invalid_station_routes() {
    for body in [BAG, FLOOR] {
        for end in 0..body.len() {
            assert!(StationTransfer::decode(&body[..end]).is_err());
        }
        assert!(StationTransfer::decode(&[body, &[0]].concat()).is_err());
        for pos in [
            6,
            10,
            15,
            body.len() - 13,
            body.len() - 5,
            body.len() - 3,
            body.len() - 1,
        ] {
            let mut changed = body.to_vec();
            changed[pos] = 128;
            assert!(StationTransfer::decode(&changed).is_err());
        }
    }
    let mut wrong = BAG.to_vec();
    wrong[17] = 1;
    assert!(StationTransfer::decode(&wrong).is_err());
    let mut same = BAG.to_vec();
    same.copy_within(11..15, 18);
    assert!(StationTransfer::decode(&same).is_err());
    let mut child = FLOOR.to_vec();
    child[11..15].copy_from_slice(&702_i32.to_be_bytes());
    assert!(StationTransfer::decode(&child).is_err());
}

/// Both W attempts preserve the same child and adjacent object slots.
///
/// # Errors
///
/// Propagates an unexpected packet codec error.
///
/// # Panics
///
/// Fails on an incorrect direction, replay counter or accepted malformed input.
#[test]
fn adjacent_object_slots() -> Result<(), protocol::equipment::Error> {
    use protocol::equipment::{Actor, Packet, Source};
    for (reference, body) in [
        (2, include_bytes!("fixtures/equipment/station-w617.bin")),
        (3, include_bytes!("fixtures/equipment/station-w643.bin")),
    ] {
        let slot = |x| Container::Object {
            square: [x, 3400, 0],
            object: 1,
            index: 0,
        };
        let packet = Packet::decode(body, Source::Client)?;
        assert!(
            packet
                == Packet::Transfer {
                    action: ActionId(reference),
                    actor: Actor::Primary,
                    phase: Phase::Request,
                    item: ItemId(700),
                    from: slot(1201),
                    to: slot(1200)
                }
        );
        assert_eq!(packet.encode()?, body.as_slice());
        coverage::record(body);
        for end in 0..body.len() {
            assert!(Packet::decode(&body[..end], Source::Client).is_err());
        }
        let mut malformed = body.to_vec();
        malformed.push(0);
        assert!(Packet::decode(&malformed, Source::Client).is_err());
        let mut same = *body;
        same.copy_within(15..29, 29);
        assert!(Packet::decode(&same, Source::Client).is_err());
    }
    Ok(())
}

/// Three W attempts target a single floor tile one step from the object.
///
/// # Errors
///
/// Propagates an unexpected packet codec error.
///
/// # Panics
///
/// Fails on an incorrect direction, counter or accepted malformed input.
#[test]
fn direct_station_drop() -> Result<(), protocol::equipment::Error> {
    use protocol::equipment::{Actor, Packet, Source};
    for (reference, body) in [
        (
            8,
            include_bytes!("fixtures/equipment/station-drop-w1061.bin"),
        ),
        (
            11,
            include_bytes!("fixtures/equipment/station-drop-w1147.bin"),
        ),
        (
            12,
            include_bytes!("fixtures/equipment/station-drop-w1177.bin"),
        ),
    ] {
        let packet = Packet::decode(body, Source::Client)?;
        assert!(
            packet
                == Packet::Transfer {
                    action: ActionId(reference),
                    actor: Actor::Primary,
                    phase: Phase::Request,
                    item: ItemId(701),
                    from: Container::Object {
                        square: [1201, 3400, 0],
                        object: 1,
                        index: 0
                    },
                    to: Container::Floor([1202, 3401, 0])
                }
        );
        assert_eq!(packet.encode()?, body.as_slice());
        coverage::record(body);
        for end in 0..body.len() {
            assert!(Packet::decode(&body[..end], Source::Client).is_err());
        }
        let mut malformed = body.to_vec();
        malformed.push(0);
        assert!(Packet::decode(&malformed, Source::Client).is_err());
        let mut extra = *body;
        extra[39] = 1;
        assert!(Packet::decode(&extra, Source::Client).is_err());
    }
    Ok(())
}
