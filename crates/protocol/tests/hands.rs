//! Official T captures of timed hand changes and the resulting ID 19 exchange.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Equip, Error, Hand, Hands, ItemId, Packet, Source},
};

/// Checks the known hand combinations and rejects unsupported action arguments.
///
/// # Errors
///
/// Propagates an unexpected error decoding or encoding a valid fixture.
///
/// # Panics
///
/// Fails on an incorrect item, hand, actor, reference or supported wire layout.
#[test]
fn timed_hand_selection() -> Result<(), Error> {
    let player = OnlineId(4);
    for (hand, body) in [
        (
            Hand::Primary,
            include_bytes!("fixtures/equipment/hand-primary.bin"),
        ),
        (
            Hand::Secondary,
            include_bytes!("fixtures/equipment/hand-secondary.bin"),
        ),
        (
            Hand::Both,
            include_bytes!("fixtures/equipment/hand-both.bin"),
        ),
    ] {
        let selection = Equip::decode(body, player)?;
        assert_eq!(selection.hand, hand);
        assert_eq!(selection.item, ItemId(700));
        assert_eq!(selection.action, ActionId(9));
        assert_eq!(Packet::decode(body, Source::Client)?.encode()?, body);
        coverage::record(body);
        for end in 0..body.len() {
            assert!(Equip::decode(&body[..end], player).is_err());
        }
        assert!(Equip::decode(&[body.as_slice(), &[0]].concat(), player).is_err());
        assert!(Equip::decode(body, OnlineId(0)).is_err());
        for offset in [3, 58, 60, 80, 99, 112, 128] {
            let mut invalid = *body;
            invalid[offset] = if offset == 3 { 0 } else { 2 };
            assert!(Equip::decode(&invalid, player).is_err());
        }
        let mut both_flags = *body;
        both_flags[99] = 1;
        both_flags[112] = 1;
        assert!(Equip::decode(&both_flags, player).is_err());
    }
    Ok(())
}

/// Matches the complete `state` sent by the server to the subsequent client `report`.
///
/// The two `expected` IDs specify which hand is empty or aliases the other.
///
/// # Errors
///
/// Propagates unexpected framing or encoding errors.
///
/// # Panics
///
/// Fails if a checked identity differs or a malformed body reaches the caller.
fn exchange(state: &[u8], report: &[u8], expected: [Option<ItemId>; 2]) -> Result<(), Error> {
    let hands = Hands::decode(state, Source::Server)?;
    let Hands::State {
        player,
        primary,
        secondary,
    } = hands
    else {
        panic!("server sent a client report")
    };
    assert_eq!(player, OnlineId(4));
    assert_eq!(
        [primary, secondary].map(|slot| slot.map(|i| i.id)),
        expected
    );
    assert_eq!(hands.encode()?, state);
    coverage::record(state);
    let echo = Hands::Report {
        assigned: true,
        primary: expected[0],
        secondary: expected[1],
    };
    assert_eq!(echo.encode()?, report);
    assert!(Hands::decode(report, Source::Client)? == echo);
    coverage::record(report);
    for (source, body) in [(Source::Server, state), (Source::Client, report)] {
        for end in 0..body.len() {
            assert!(Hands::decode(&body[..end], source).is_err());
        }
        assert!(Hands::decode(&[body, &[0]].concat(), source).is_err());
        assert!(Packet::decode(body, source).is_err());
    }
    Ok(())
}

/// Verifies distinct, secondary-only and shared slot occupancy, including invalid aliases.
///
/// # Errors
///
/// Propagates a failure to decode or serialize the T1744, T1804 or T2907 exchanges.
///
/// # Panics
///
/// Fails if either direction loses an ID or accepts a duplicate or missing primary.
#[test]
fn secondary_hand_exchange() -> Result<(), Error> {
    let first = Some(ItemId(700));
    let second = Some(ItemId(701));
    let pair = include_bytes!("fixtures/equipment/hands-pair.bin");
    exchange(
        pair,
        include_bytes!("fixtures/equipment/hands-pair-report.bin"),
        [first, second],
    )?;
    exchange(
        include_bytes!("fixtures/equipment/hands-left.bin"),
        include_bytes!("fixtures/equipment/hands-left-report.bin"),
        [None, second],
    )?;
    exchange(
        include_bytes!("fixtures/equipment/hands-shared.bin"),
        include_bytes!("fixtures/equipment/hands-shared-report.bin"),
        [first, first],
    )?;
    let mut duplicate = *pair;
    duplicate[243..247].copy_from_slice(&700_i32.to_be_bytes());
    assert!(Hands::decode(&duplicate, Source::Server).is_err());
    assert!(Hands::decode(&[0x86, 0, 19, 0, 4, 0, 2], Source::Server).is_err());
    assert!(Hands::decode(&[0x86, 0, 19, 0, 4, 2, 0], Source::Server).is_err());
    Ok(())
}
