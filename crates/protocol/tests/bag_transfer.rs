//! Ordered transfers into and out of a carried container in T3759–3903.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Item, ItemId, Phase},
    login::Error,
    objects::{BagRoute, BagTransfer, Square},
};

/// One sanitized request, two server phases and their shared semantic fields.
struct Case {
    /// Full primary-slot request.
    request: &'static [u8],
    /// Server acceptance of that request.
    accept: &'static [u8],
    /// Server completion with the same endpoints.
    done: &'static [u8],
    /// Confirmed server duration in milliseconds.
    millis: i64,
    /// Expected instance identities and direction.
    expected: BagTransfer,
}

/// Three single-child transfers referencing the same bag.
const CASES: [Case; 3] = [
    Case {
        request: include_bytes!("fixtures/equipment/bag-put.bin"),
        accept: include_bytes!("fixtures/equipment/bag-put-accept.bin"),
        done: include_bytes!("fixtures/equipment/bag-put-done.bin"),
        millis: 288,
        expected: BagTransfer {
            action: ActionId(9),
            item: ItemId(701),
            bag: ItemId(700),
            route: BagRoute::Store,
        },
    },
    Case {
        request: include_bytes!("fixtures/equipment/bag-take.bin"),
        accept: include_bytes!("fixtures/equipment/bag-take-accept.bin"),
        done: include_bytes!("fixtures/equipment/bag-take-done.bin"),
        millis: 720,
        expected: BagTransfer {
            action: ActionId(10),
            item: ItemId(701),
            bag: ItemId(700),
            route: BagRoute::Retrieve,
        },
    },
    Case {
        request: include_bytes!("fixtures/equipment/bag-drop.bin"),
        accept: include_bytes!("fixtures/equipment/bag-drop-accept.bin"),
        done: include_bytes!("fixtures/equipment/bag-drop-done.bin"),
        millis: 1200,
        expected: BagTransfer {
            action: ActionId(11),
            item: ItemId(702),
            bag: ItemId(700),
            route: BagRoute::Drop(Square {
                x: 1200,
                y: 3400,
                z: 0,
            }),
        },
    },
];

/// Carried bag endpoints survive completion even when the child becomes a floor object.
///
/// # Errors
///
/// Propagates an unexpected fixture or encoding failure.
///
/// # Panics
///
/// Fails on any incorrect identity, endpoint or response byte.
#[test]
fn bag_transfers() -> Result<(), Error> {
    for case in CASES {
        let transfer = BagTransfer::decode(case.request)?;
        assert_eq!(transfer, case.expected);
        coverage::record(case.request);
        for (phase, fixture) in [
            (Phase::Accepted(case.millis), case.accept),
            (Phase::Done(case.millis), case.done),
        ] {
            assert_eq!(transfer.reply(OnlineId(4), phase)?, fixture);
            coverage::record(fixture);
        }
    }
    Ok(())
}

/// T3768 and T3855 update the same child, with distinct bag and player identifiers.
///
/// # Errors
///
/// Propagates unexpected server encoding errors.
///
/// # Panics
///
/// Fails if the wrong endpoint, item identity, state or direction is accepted.
#[test]
fn bag_updates() -> Result<(), Box<dyn std::error::Error>> {
    let player = OnlineId(4);
    let item = Item {
        id: ItemId(701),
        registry: 17,
        fields: &[0; 217],
    };
    let put = CASES[0].expected;
    let take = CASES[1].expected;
    let addition = include_bytes!("fixtures/equipment/bag-add.bin");
    let removal = include_bytes!("fixtures/equipment/bag-remove.bin");
    assert_eq!(put.addition(player, item)?, addition.as_slice());
    coverage::record(addition);
    assert_eq!(take.removal(player)?, removal.as_slice());
    coverage::record(removal);
    assert!(take.addition(player, item).is_err());
    assert!(put.removal(player).is_err());
    assert!(put.addition(OnlineId(1024), item).is_err());
    assert!(take.removal(OnlineId(-1)).is_err());
    for bad in [
        Item {
            id: put.bag,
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
        assert!(put.addition(player, bad).is_err());
    }
    Ok(())
}

/// The request names one child and one different parent in the current inventory.
///
/// # Panics
///
/// Fails on acceptance of a malformed request, slot substitution or self-containment.
#[test]
fn invalid_bag_requests() {
    for case in CASES {
        let request = case.request;
        for end in 0..request.len() {
            assert!(BagTransfer::decode(&request[..end]).is_err());
        }
        assert!(BagTransfer::decode(&[request, &[0]].concat()).is_err());
        let bag = if case.expected.route == BagRoute::Store {
            21
        } else {
            18
        };
        for offset in [2, 4, 6, 10, 15, 17, bag - 1, request.len() - 1] {
            let mut corrupted = request.to_vec();
            corrupted[offset] ^= 1;
            assert!(BagTransfer::decode(&corrupted).is_err(), "offset {offset}");
        }
        for id in [-1, case.expected.item.0] {
            let mut corrupted = request.to_vec();
            corrupted[bag..bag + 4].copy_from_slice(&id.to_be_bytes());
            assert!(BagTransfer::decode(&corrupted).is_err());
        }
    }
}
