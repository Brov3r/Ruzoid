//! Ordered pickup exchange captured with the stock server and client in T678–699.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Actor, Container, Group, Item, ItemId, Packet, Phase},
    login::Error,
    objects::{Object, Pickup, Response, Square},
};

/// Complete client request selecting a floor item by its world object.
const REQUEST: &[u8] = include_bytes!("fixtures/equipment/pickup.bin");

/// A pickup retains its source until the square and inventory updates are applied.
///
/// # Errors
///
/// Propagates an unexpected failure to decode the request or generate a reply.
///
/// # Panics
///
/// Fails if an identity, square, duration or encoded reply differs from the capture.
#[test]
fn pickup_exchange() -> Result<(), Box<dyn std::error::Error>> {
    let player = OnlineId(4);
    let pickup = Pickup::decode(REQUEST)?;
    let square = Square {
        x: 1200,
        y: 3400,
        z: 0,
    };
    assert_eq!(
        pickup,
        Pickup {
            action: ActionId(8),
            item: ItemId(700),
            square
        }
    );
    coverage::record(REQUEST);
    let accept = include_bytes!("fixtures/equipment/pickup-accept.bin");
    assert_eq!(
        pickup.reply(player, Phase::Accepted(1000))?,
        accept.as_slice()
    );
    coverage::record(accept);
    let removal = include_bytes!("fixtures/equipment/pickup-remove.bin");
    let object = Object { square, index: 1 };
    assert_eq!(Response::RemoveItem(object).encode()?, removal.as_slice());
    coverage::record(removal);
    let addition = include_bytes!("fixtures/equipment/pickup-add.bin");
    let packet = Packet::Add {
        target: Container::Inventory(Actor::Online(player)),
        groups: vec![Group {
            item: Item {
                registry: 17,
                id: pickup.item,
                fields: &[0; 93],
            },
            second: None,
        }],
    };
    assert_eq!(packet.encode()?, addition.as_slice());
    coverage::record(addition);
    let done = include_bytes!("fixtures/equipment/pickup-done.bin");
    assert_eq!(pickup.reply(player, Phase::Done(1000))?, done.as_slice());
    coverage::record(done);
    Ok(())
}

/// A transfer cannot substitute a child, change the recipient or claim multiple items.
///
/// # Panics
///
/// Fails on acceptance of any incomplete or altered request below.
#[test]
fn invalid_pickup_requests() {
    for end in 0..REQUEST.len() {
        assert!(Pickup::decode(&REQUEST[..end]).is_err());
    }
    assert!(Pickup::decode(&[REQUEST, &[0]].concat()).is_err());
    for (offset, value) in [
        (2, 121),
        (3, 0),
        (4, 2),
        (6, 1),
        (10, 2),
        (14, 0),
        (15, 9),
        (16, 1),
        (20, 1),
        (24, 32),
        (29, 8),
        (31, 1),
        (32, 4),
    ] {
        let mut malformed = REQUEST.to_vec();
        malformed[offset] = value;
        assert!(Pickup::decode(&malformed).is_err(), "offset {offset}");
    }
    let mut missing = REQUEST.to_vec();
    missing[25..29].fill(0xff);
    assert!(Pickup::decode(&missing).is_err());
}

/// Both reply phases validate identities even when the source has been cleared.
///
/// # Errors
///
/// Propagates rejection of the original request.
///
/// # Panics
///
/// Fails if an invalid phase, identity or duration produces a server message.
#[test]
fn invalid_pickup_replies() -> Result<(), Error> {
    let pickup = Pickup::decode(REQUEST)?;
    for phase in [Phase::Request, Phase::Done(-1), Phase::Accepted(-1)] {
        assert!(pickup.reply(OnlineId(4), phase).is_err());
    }
    for phase in [Phase::Accepted(10), Phase::Done(10)] {
        for id in [-1, 1024] {
            assert!(pickup.reply(OnlineId(id), phase).is_err());
        }
        for bad in [
            Pickup {
                item: ItemId(-1),
                ..pickup
            },
            Pickup {
                action: ActionId(0),
                ..pickup
            },
            Pickup {
                square: Square {
                    z: 32,
                    ..pickup.square
                },
                ..pickup
            },
        ] {
            assert!(bad.reply(OnlineId(4), phase).is_err());
        }
    }
    Ok(())
}
