//! Source-derived ID 120 variants kept outside the captured-byte collector.

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, ItemId, Phase},
    objects::{BagDeposit, DepositSource, Square, reject_transfer, transfer_rejection},
};

/// Checks the authoritative online ID substitutions in both direct routes.
///
/// # Errors
///
/// Propagates an unexpected decode or reply failure.
///
/// # Panics
///
/// Fails on changed endpoints, missing bounds checks or incorrect duration.
#[test]
fn direct_routes() -> Result<(), protocol::login::Error> {
    let bags = [
        134, 0, 120, 7, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 4, 8, 0, 0, 0, 0, 0, 6, 8, 0, 0, 0, 0, 0, 7,
        0,
    ];
    let floor = [
        134, 0, 120, 7, 1, 0, 0, 0, 0, 0, 1, 255, 255, 255, 255, 2, 0, 0, 0, 42, 0, 0, 0, 43, 0, 0,
        0, 0, 4, 8, 0, 0, 0, 0, 0, 7, 0,
    ];
    let player = OnlineId(3);
    for bytes in [&bags[..], &floor[..]] {
        for end in 0..bytes.len() {
            assert!(BagDeposit::decode(&bytes[..end]).is_err());
        }
        assert!(BagDeposit::decode(&[bytes, &[0]].concat()).is_err());
        let deposit = BagDeposit::decode(bytes)?;
        assert_eq!(deposit.destination().bag, ItemId(7));
        assert_eq!(deposit.destination().item, ItemId(4));
        assert!(deposit.reply(player, Phase::Request).is_err());
        assert!(deposit.reply(player, Phase::Done(-1)).is_err());
        assert!(deposit.reply(OnlineId(1024), Phase::Accepted(1)).is_err());
    }
    let request = BagDeposit::decode(&bags)?;
    assert_eq!(request.source(), DepositSource::Bag(ItemId(6)));
    assert_eq!(
        request.reply(player, Phase::Done(720))?,
        [
            134, 0, 120, 7, 3, 0, 3, 0, 0, 0, 1, 0, 0, 0, 4, 8, 0, 3, 0, 0, 0, 6, 8, 0, 3, 0, 0, 0,
            7, 4, 0, 0, 0, 0, 0, 0, 2, 208
        ]
    );
    let request = BagDeposit::decode(&floor)?;
    assert_eq!(
        request.source(),
        DepositSource::Floor(Square { x: 42, y: 43, z: 0 })
    );
    assert_eq!(
        request.reply(player, Phase::Accepted(1000))?,
        [
            134, 0, 120, 7, 2, 0, 3, 0, 0, 0, 1, 255, 255, 255, 255, 2, 0, 0, 0, 42, 0, 0, 0, 43,
            0, 0, 0, 0, 4, 8, 0, 3, 0, 0, 0, 7, 4, 0, 0, 0, 0, 0, 0, 3, 232
        ]
    );
    assert_eq!(
        request.reply(player, Phase::Done(1000))?,
        [
            134, 0, 120, 7, 3, 0, 3, 0, 0, 0, 1, 255, 255, 255, 255, 0, 8, 0, 3, 0, 0, 0, 7, 4, 0,
            0, 0, 0, 0, 0, 3, 232
        ]
    );
    for (offset, value) in [
        (3, 0),
        (6, 3),
        (10, 2),
        (17, 1),
        (21, 4),
        (24, 1),
        (28, 4),
        (28, 6),
        (29, 4),
    ] {
        let mut bad = bags;
        bad[offset] = value;
        assert!(BagDeposit::decode(&bad).is_err());
    }
    Ok(())
}

/// Reject has no endpoints and cannot cancel a timed action.
///
/// # Errors
///
/// Propagates a refusal framing error.
///
/// # Panics
///
/// Fails if a missing, zero, extended or misdirected reference is accepted.
#[test]
fn rejection() -> Result<(), protocol::login::Error> {
    let expected = [134, 0, 120, 255, 0];
    assert_eq!(reject_transfer(ActionId(255))?, expected);
    assert_eq!(transfer_rejection(&expected)?, ActionId(255));
    assert!(reject_transfer(ActionId(0)).is_err());
    for bytes in [
        &expected[..4],
        &[134, 0, 120, 1, 0, 0],
        &[134, 0, 120, 0, 0],
        &[134, 0, 121, 1, 0],
        &[134, 0, 120, 1, 1],
    ] {
        assert!(transfer_rejection(bytes).is_err());
    }
    Ok(())
}
