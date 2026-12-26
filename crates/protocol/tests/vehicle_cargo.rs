//! Observed cargo transactions and independent checks of source-derived responses.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Item, ItemId, Packet, Phase, Source},
    objects::{Square, VehicleId, VehicleTransfer, reject_transfer, transfer_rejection},
};

/// Captured vehicle deposit from the primary inventory to the trunk.
const DEPOSIT: &[u8] = include_bytes!("fixtures/vehicles/cargo-trunk.bin");

/// Checks the common item and individual targets in three captured deposits.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete client message.
///
/// # Panics
///
/// Fails on an incorrect direction, vehicle, identity, part or cancellation.
#[test]
fn captured_cargo() -> Result<(), protocol::login::Error> {
    for (body, reference, part) in [
        (
            include_bytes!("fixtures/vehicles/cargo-seat.bin").as_slice(),
            5,
            5,
        ),
        (
            include_bytes!("fixtures/vehicles/cargo-glove.bin").as_slice(),
            6,
            6,
        ),
        (DEPOSIT, 7, 1),
    ] {
        assert_eq!(
            VehicleTransfer::decode(body)?,
            VehicleTransfer {
                action: ActionId(reference),
                item: ItemId(700),
                square: Square {
                    x: 1200,
                    y: 3400,
                    z: 0
                },
                vehicle: VehicleId(1),
                part,
                deposit: true,
            }
        );
        coverage::record(body);
    }
    let cancel = include_bytes!("fixtures/vehicles/cargo-cancel.bin");
    assert_eq!(transfer_rejection(cancel)?, ActionId(5));
    assert_eq!(&reject_transfer(ActionId(5))?, cancel);
    assert!(VehicleTransfer::decode(cancel).is_err());
    coverage::record(cancel);
    Ok(())
}

/// Constructs the inverse request by exchanging only its two endpoint records.
fn withdrawal() -> Vec<u8> {
    [
        &DEPOSIT[..15],
        &DEPOSIT[18..32],
        &DEPOSIT[15..18],
        &DEPOSIT[32..],
    ]
    .concat()
}

/// Checks the server messages against captured root and stationary transfers.
///
/// # Errors
///
/// Propagates an unexpected codec rejection in either direction.
///
/// # Panics
///
/// Fails if a response differs beyond its endpoint, or a request is aliased.
#[test]
fn cargo_replies() -> Result<(), protocol::equipment::Error> {
    let deposit = VehicleTransfer::decode(DEPOSIT)?;
    let take = VehicleTransfer::decode(&withdrawal())?;
    assert_eq!(
        take,
        VehicleTransfer {
            deposit: false,
            ..deposit
        }
    );
    let endpoint = &DEPOSIT[18..32];
    for (body, phase) in [
        (
            include_bytes!("fixtures/equipment/put-accept.bin"),
            Phase::Accepted(100),
        ),
        (
            include_bytes!("fixtures/equipment/put-done.bin"),
            Phase::Done(100),
        ),
    ] {
        let mut expected = *body;
        expected[18..32].copy_from_slice(endpoint);
        assert_eq!(deposit.reply(OnlineId(4), phase)?, expected);
        let reversed = [&body[..15], endpoint, &body[15..18], &body[32..]].concat();
        assert_eq!(take.reply(OnlineId(4), phase)?, reversed);
    }
    let mut add = *include_bytes!("fixtures/equipment/add-world.bin");
    let Packet::Add { groups, .. } = Packet::decode(&add, Source::Server)? else {
        panic!("missing group");
    };
    let item = groups[0].item;
    let message = deposit.addition(item)?;
    assert!(take.addition(item).is_err());
    assert!(
        deposit
            .addition(Item {
                id: ItemId(701),
                ..item
            })
            .is_err()
    );
    add[3..17].copy_from_slice(endpoint);
    assert_eq!(message, add);
    let mut remove = *include_bytes!("fixtures/equipment/remove-world.bin");
    remove[3..17].copy_from_slice(endpoint);
    assert_eq!(take.removal()?, remove);
    assert!(deposit.removal().is_err());
    Ok(())
}

/// Rejects incomplete, ambiguous or non-CarNormal cargo requests and forged replies.
///
/// # Panics
///
/// Fails if the wrong endpoint, count, phase, owner, ID, coordinates or part passes.
#[test]
fn cargo_framing() {
    for (body, vehicle, root) in [(DEPOSIT, 18, 15), (&withdrawal(), 15, 29)] {
        for end in 0..body.len() {
            assert!(VehicleTransfer::decode(&body[..end]).is_err());
        }
        assert!(VehicleTransfer::decode(&[body, &[0]].concat()).is_err());
        for (offset, byte) in [
            (0, 0),
            (2, 125),
            (3, 0),
            (4, 2),
            (6, 1),
            (10, 2),
            (11, 255),
            (root, 8),
            (root + 2, 1),
            (vehicle, 4),
            (vehicle, 5),
            (vehicle + 1, 128),
            (vehicle + 5, 1),
            (vehicle + 9, 32),
            (vehicle + 10, 255),
            (vehicle + 13, 0),
            (vehicle + 13, 7),
            (32, 4),
        ] {
            let mut bad = body.to_vec();
            bad[offset] = byte;
            assert!(VehicleTransfer::decode(&bad).is_err(), "offset {offset}");
        }
        let mut bad = body.to_vec();
        bad[vehicle + 10..vehicle + 12].copy_from_slice(&i16::MAX.to_be_bytes());
        assert!(VehicleTransfer::decode(&bad).is_err());
        let request = VehicleTransfer::decode(body).unwrap();
        for phase in [Phase::Request, Phase::Accepted(-1), Phase::Done(-1)] {
            assert!(request.reply(OnlineId(4), phase).is_err());
        }
        assert!(request.reply(OnlineId(1024), Phase::Accepted(100)).is_err());
    }
}

/// Checks bounds on independent additions to one previously introduced part.
///
/// # Panics
///
/// Fails on duplicate items, invalid instances, missing fields, impossible
/// targets or incorrect list and envelope limits.
#[test]
fn cargo_groups() {
    let request = VehicleTransfer::decode(DEPOSIT).unwrap();
    let contents = |part, items: &[Item<'_>]| {
        VehicleTransfer::contents(request.square, request.vehicle, part, items)
    };
    let item = Item {
        id: ItemId(700),
        registry: 20,
        fields: &[0; 9],
    };
    let second = Item {
        id: ItemId(701),
        ..item
    };
    for part in 1..=6 {
        let body = contents(part, &[item, second]).unwrap();
        assert_eq!(&body[15..19], &[0, u8::try_from(part).unwrap(), 0, 2]);
        assert_eq!(body.len(), 19 + 2 * 24);
        assert_eq!(&body[30..34], &700_i32.to_be_bytes());
        assert_eq!(&body[54..58], &701_i32.to_be_bytes());
    }
    for part in [-1, 0, 7, i16::MAX] {
        assert!(contents(part, &[item]).is_err());
    }
    for bad in [
        Item {
            id: ItemId(0),
            ..item
        },
        Item {
            registry: -1,
            ..item
        },
        Item {
            fields: &[],
            ..item
        },
        Item {
            fields: &[0; 4090],
            ..item
        },
    ] {
        assert!(contents(1, &[bad]).is_err());
    }
    assert!(contents(1, &[]).is_err());
    assert!(contents(1, &[item, item]).is_err());
    let items = std::array::from_fn::<_, 33, _>(|i| Item {
        id: ItemId(700 + i32::try_from(i).unwrap()),
        ..item
    });
    assert!(contents(1, &items[..32]).is_ok());
    assert!(contents(1, &items).is_err());
    let large = items.map(|i| Item {
        fields: &[0; 4089],
        ..i
    });
    assert!(contents(1, &large[..3]).is_ok());
    assert!(contents(1, &large[..4]).is_err());
}
