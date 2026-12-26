//! Trade invitation ownership, withdrawal, rejection and private refusal.

use super::*;
use crate::events::Decision;

#[path = "exchange.rs"]
mod exchange;

/// Observed client request for the peer with online ID four.
const REQUEST: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/social-trading-request.bin");
/// Observed withdrawal by the same sender.
const CLOSE: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/social-trading-closed.bin");
/// Source-derived negative reply to player eight.
const REJECT: &[u8] = &[0x86, 1, 7, 0, 0, 0, 8];
/// Source-derived positive reply to player eight.
const ACCEPT: &[u8] = &[0x86, 1, 6, 0, 0, 0, 8];

/// Checks private relay, duplicate suppression and role-specific controls.
///
/// # Errors
///
/// Propagates setup, dispatch and delivery failures.
///
/// # Panics
///
/// Fails if an unrelated peer can withdraw, reject or receive the request.
#[test]
fn invitation_and_rejection() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "Alice", 8, 100.)?;
    let (b, mut bob) = member(&mut hub, "Bob", 4, 101.)?;
    let (c, carol) = member(&mut hub, "Carol", 12, 101.)?;
    hub.dispatch(a, REQUEST)?;
    hub.dispatch(a, REQUEST)?;
    let invitation = bob.delivery.rx.try_recv()?;
    assert_eq!(&*invitation.body, &[0x86, 1, 5, 0, 8, 0, 4]);
    assert_eq!(invitation.subject, Some((OnlineId(8), a)));
    assert!(matches!(invitation.mode, Mode::Reliable));
    assert!(hub.dispatch(c, REJECT).is_err());
    assert!(hub.dispatch(c, CLOSE).is_err());
    hub.dispatch(b, REJECT)?;
    let rejection = alice.delivery.rx.try_recv()?;
    assert_eq!(&*rejection.body, &[0x86, 1, 7, 0, 4, 0, 8]);
    assert_eq!(rejection.subject, Some((OnlineId(4), b)));
    assert!(hub.dispatch(b, REJECT).is_err());
    assert!(hub.dispatch(b, ACCEPT).is_err());
    assert!(bob.delivery.rx.is_empty() && carol.delivery.rx.is_empty());
    assert!(alice.delivery.rx.is_empty());
    Ok(())
}

/// Checks refusal without an exchange and all-or-nothing reply capacity.
///
/// # Errors
///
/// Propagates setup, dispatch or mailbox failures.
///
/// # Panics
///
/// Fails if either participant receives success or a partial response.
#[test]
fn acceptance_refuses_both() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "Alice", 8, 100.)?;
    let (b, mut bob) = member(&mut hub, "Bob", 4, 101.)?;
    hub.dispatch(a, REQUEST)?;
    bob.delivery.rx.try_recv()?;
    let tx = hub.members[&a].mailbox.tx.clone();
    let held = tx
        .try_reserve_many(tx.max_capacity())
        .map_err(|_| Error::Length)?;
    assert!(hub.dispatch(b, ACCEPT).is_err());
    assert!(bob.delivery.rx.is_empty());
    drop(held);
    hub.dispatch(b, ACCEPT)?;
    for participant in [&mut alice, &mut bob] {
        let reply = participant.delivery.rx.try_recv()?;
        assert_eq!(
            &*reply.body,
            social::message(
                ChatId(5),
                Kind::Server,
                "Server",
                "Item exchange is unavailable. No items were transferred."
            )?
        );
        assert!(participant.delivery.rx.is_empty());
    }
    assert!(hub.members[&a].mailbox.trade.is_none());
    assert!(hub.dispatch(b, ACCEPT).is_err());
    Ok(())
}

/// Checks stale and distant invitations and a primary sender's own withdrawal.
///
/// # Errors
///
/// Propagates setup and delivery failures.
///
/// # Panics
///
/// Fails on a stale reply, a leaked refusal or a reopened invitation.
#[test]
fn withdrawal_and_distance() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "Alice", 8, 100.)?;
    let (b, mut bob) = member(&mut hub, "Bob", 4, 101.)?;
    let (c, mut carol) = member(&mut hub, "Carol", 12, 900.)?;
    hub.dispatch(c, REQUEST)?;
    assert!(carol.delivery.rx.try_recv()?.subject.is_none());
    assert!(bob.delivery.rx.is_empty());
    hub.dispatch(a, REQUEST)?;
    bob.delivery.rx.try_recv()?;
    hub.dispatch(a, CLOSE)?;
    assert!(hub.dispatch(a, CLOSE).is_err());
    assert!(hub.dispatch(b, ACCEPT).is_err());
    hub.dispatch(a, REQUEST)?;
    bob.delivery.rx.try_recv()?;
    hub.members.get_mut(&a).unwrap().mailbox.trade = Some((b, Instant::now()));
    assert!(hub.dispatch(b, REJECT).is_err());
    hub.leave(a);
    assert!(hub.dispatch(a, REQUEST).is_err());
    assert!(hub.dispatch(b, ACCEPT).is_err());
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    Ok(())
}

/// Checks cancellation before dispatch and absence of state or notifications.
///
/// # Errors
///
/// Propagates setup and dispatch failures.
///
/// # Panics
///
/// Fails if the event names another recipient or a veto leaves an invitation.
#[test]
fn cancelled_invitation() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "Alice", 8, 100.)?;
    let (b, bob) = member(&mut hub, "Bob", 4, 101.)?;
    assert_eq!(b, SessionId(104));
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |event, edit| {
            assert_eq!(event.action, Action::TradeRequest(SessionId(104)));
            assert!(matches!(edit, Edit::None));
            Decision::Cancel
        });
    hub.dispatch(a, REQUEST)?;
    assert!(hub.members[&a].mailbox.trade.is_none());
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    Ok(())
}
