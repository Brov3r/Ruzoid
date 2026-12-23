//! Source-derived ground bag transfers without captured coverage credit.

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Item, ItemId, Phase},
    login::Error,
    objects::{GroundBagTransfer, Pickup, Square},
};

/// One child from local inventory zero to a world item at (513, 772, -2).
const STORE: [u8; 33] = [
    134, 0, 120, 9, 1, 0, 0, 0, 0, 0, 1, 0, 0, 2, 189, 7, 0, 0, 2, 0, 0, 2, 1, 0, 0, 3, 4, 254, 0,
    0, 2, 188, 0,
];

/// The same direct child and bag in reverse endpoint order.
const TAKE: [u8; 33] = [
    134, 0, 120, 9, 1, 0, 0, 0, 0, 0, 1, 0, 0, 2, 189, 2, 0, 0, 2, 1, 0, 0, 3, 4, 254, 0, 0, 2,
    188, 7, 0, 0, 0,
];

/// One child with an eight-byte record in a synthetic dictionary.
const CHILD: Item<'static> = Item {
    id: ItemId(701),
    registry: 17,
    fields: &[0],
};

/// Checks both directions against explicit endpoint fields and duration bytes.
///
/// # Errors
///
/// Propagates an unexpected codec rejection.
///
/// # Panics
///
/// Fails if the child is confused with the world object, the wrong endpoint
/// is cleared, or a local slot survives in the server reply.
#[test]
fn transaction_phases() -> Result<(), Error> {
    let store = GroundBagTransfer::decode(&STORE)?;
    let take = GroundBagTransfer::decode(&TAKE)?;
    assert_eq!(
        store,
        GroundBagTransfer {
            action: ActionId(9),
            item: ItemId(701),
            bag: ItemId(700),
            square: Square {
                x: 513,
                y: 772,
                z: -2
            },
            deposit: true,
        }
    );
    assert_eq!(
        take,
        GroundBagTransfer {
            deposit: false,
            ..store
        }
    );
    let player = OnlineId(260);
    let accepted = Phase::Accepted(750);
    let done = Phase::Done(750);
    let mut store_reply = [
        134, 0, 120, 9, 2, 1, 4, 0, 0, 0, 1, 0, 0, 2, 189, 7, 1, 4, 2, 0, 0, 2, 1, 0, 0, 3, 4, 254,
        0, 0, 2, 188, 4, 0, 0, 0, 0, 0, 0, 2, 238,
    ];
    assert_eq!(store.reply(player, accepted)?, store_reply);
    store_reply[4] = 3;
    assert_eq!(store.reply(player, done)?, store_reply);
    assert_eq!(
        take.reply(player, accepted)?,
        [
            134, 0, 120, 9, 2, 1, 4, 0, 0, 0, 1, 0, 0, 2, 189, 2, 0, 0, 2, 1, 0, 0, 3, 4, 254, 0,
            0, 2, 188, 7, 1, 4, 4, 0, 0, 0, 0, 0, 0, 2, 238,
        ]
    );
    assert_eq!(
        take.reply(player, done)?,
        [
            134, 0, 120, 9, 3, 1, 4, 0, 0, 0, 1, 0, 0, 2, 189, 0, 7, 1, 4, 4, 0, 0, 0, 0, 0, 0, 2,
            238
        ]
    );
    Ok(())
}

/// Checks the public ground-bag notifications independently of the private inventory.
///
/// # Errors
///
/// Propagates an unexpected rejection of a supported record.
///
/// # Panics
///
/// Fails on an incorrect container, group, instance, size or content payload.
#[test]
fn public_updates() -> Result<(), Error> {
    let store = GroundBagTransfer::decode(&STORE)?;
    let take = GroundBagTransfer::decode(&TAKE)?;
    assert_eq!(
        store.update(CHILD)?,
        [
            134, 0, 125, 2, 0, 0, 2, 1, 0, 0, 3, 4, 254, 0, 0, 2, 188, 0, 1, 0, 0, 0, 1, 0, 0, 0,
            8, 0, 17, 255, 0, 0, 2, 189, 0,
        ]
    );
    assert_eq!(
        take.update(CHILD)?,
        [
            134, 0, 126, 2, 0, 0, 2, 1, 0, 0, 3, 4, 254, 0, 0, 2, 188, 0, 1, 0, 0, 2, 189
        ]
    );
    let full = Item {
        fields: &[0; 4089],
        ..CHILD
    };
    assert_eq!(store.update(full)?.len(), 4123);
    for invalid in [
        Item {
            registry: -1,
            ..CHILD
        },
        Item {
            fields: &[],
            ..CHILD
        },
        Item {
            fields: &[0; 4090],
            ..CHILD
        },
    ] {
        assert!(store.update(invalid).is_err());
    }
    Ok(())
}

/// Invalid proposals and manually constructed invalid responses fail closed.
///
/// # Errors
///
/// Propagates an unexpected rejection of a valid request.
///
/// # Panics
///
/// Fails if a malformed endpoint, foreign actor, extra entry, unsupported
/// option, invalid item or out-of-range server field is accepted.
#[test]
fn reject_invalid_transfers() -> Result<(), Error> {
    for (body, slot, kind, x, z, bag) in [(STORE, 17, 18, 19, 27, 31), (TAKE, 31, 15, 16, 24, 28)] {
        for end in 0..body.len() {
            assert!(GroundBagTransfer::decode(&body[..end]).is_err());
        }
        let mut oversized = body.to_vec();
        oversized.push(0);
        assert!(GroundBagTransfer::decode(&oversized).is_err());
        for (index, value) in [
            (3, 0),
            (4, 2),
            (6, 1),
            (10, 2),
            (slot, 1),
            (kind, 8),
            (x, 1),
            (z, 32),
            (bag, 189),
            (32, 4),
        ] {
            let mut invalid = body;
            invalid[index] = value;
            assert!(GroundBagTransfer::decode(&invalid).is_err());
        }
        let transfer = GroundBagTransfer::decode(&body)?;
        assert!(
            transfer
                .update(Item {
                    id: transfer.bag,
                    ..CHILD
                })
                .is_err()
        );
        for (id, phase) in [
            (OnlineId(0), Phase::Request),
            (OnlineId(-1), Phase::Done(0)),
            (OnlineId(1024), Phase::Accepted(0)),
            (OnlineId(0), Phase::Done(-1)),
        ] {
            assert!(transfer.reply(id, phase).is_err());
        }
        for invalid in [
            GroundBagTransfer {
                bag: CHILD.id,
                ..transfer
            },
            GroundBagTransfer {
                bag: ItemId(0),
                ..transfer
            },
            GroundBagTransfer {
                action: ActionId(0),
                ..transfer
            },
            GroundBagTransfer {
                square: Square {
                    x: -1,
                    ..transfer.square
                },
                ..transfer
            },
        ] {
            assert!(invalid.reply(OnlineId(0), Phase::Done(0)).is_err());
            assert!(invalid.update(CHILD).is_err());
        }
    }
    let mut whole = TAKE;
    whole[11..15].fill(255);
    assert!(GroundBagTransfer::decode(&whole).is_err());
    assert_eq!(Pickup::decode(&whole)?.item, ItemId(700));
    assert!(Pickup::decode(&TAKE).is_err());
    Ok(())
}
