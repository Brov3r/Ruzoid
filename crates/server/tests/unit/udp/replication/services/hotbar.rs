//! Captured player hotbars and private correction under inventory authority.

use super::*;
use protocol::{character::Clothing, equipment::ItemId};

/// Stock V151 layout without a belt.
const BACK: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/services/199-v151.bin");
/// Stock V317 layout partway through adding the belt.
const PARTIAL: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/services/199-v317.bin");
/// Stock V54 layout after both belt slots become available.
const BELT: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/services/199-v54.bin");

/// Compares all captured layouts against a committed belt in both directions.
///
/// # Errors
///
/// Propagates setup, routing, encoding and private delivery failures.
///
/// # Panics
///
/// Fails on an incorrect correction, repeated divergence, equipment change or public leak.
#[test]
fn hotbar_resync() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (from, mut owner) = member(&mut hub, "Alice", 0, 100.)?;
    let (_, other) = member(&mut hub, "Boris", 4, 101.)?;
    let (_, definitions) = crate::wardrobe::starter()?;
    let id = ItemId(701);
    let (_, inventory) = hub
        .members
        .get_mut(&from)
        .unwrap()
        .inventory
        .as_mut()
        .unwrap();
    inventory.insert(Clothing::loot(id, "Belt2", &definitions)?)?;
    let expected = [
        inventory.sync_clothing(OnlineId(0))?,
        inventory.sync_visuals(OnlineId(0))?,
    ];
    hub.dispatch(from, BACK)?;
    hub.dispatch(from, PARTIAL)?;
    assert!(owner.delivery.rx.is_empty());
    hub.dispatch(from, BELT)?;
    hub.dispatch(from, BELT)?;
    for body in expected {
        let reply = owner.delivery.rx.try_recv()?;
        assert_eq!(&*reply.body, body);
        assert!(matches!(reply.mode, Mode::Ordered(Channel(0))));
        assert!(reply.subject.is_none());
    }
    let (_, inventory) = hub
        .members
        .get_mut(&from)
        .unwrap()
        .inventory
        .as_mut()
        .unwrap();
    assert!(!inventory.worn(id));
    inventory.set_worn(id, true)?;
    let expected = [
        inventory.sync_clothing(OnlineId(0))?,
        inventory.sync_visuals(OnlineId(0))?,
    ];
    hub.dispatch(from, BELT)?;
    assert!(owner.delivery.rx.is_empty());
    hub.dispatch(from, BACK)?;
    for body in expected {
        assert_eq!(&*owner.delivery.rx.try_recv()?.body, body);
    }
    assert!(hub.members[&from].inventory.as_ref().unwrap().1.worn(id));
    assert!(owner.delivery.rx.is_empty() && owner.delivery.effects_rx.is_empty());
    assert!(other.delivery.rx.is_empty() && other.delivery.effects_rx.is_empty());
    Ok(())
}

/// Confines the check to the authenticated OnlineID and exact captured table keys.
///
/// # Errors
///
/// Propagates setup and admission errors.
///
/// # Panics
///
/// Fails on an accepted foreign actor, stale member or malformed table.
#[test]
fn hotbar_authority() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (from, owner) = member(&mut hub, "Alice", 0, 100.)?;
    let (other, neighbor) = member(&mut hub, "Bob", 4, 101.)?;
    assert!(hub.dispatch(other, BELT).is_err());
    assert!(hub.dispatch(SessionId(99), BELT).is_err());
    for index in [3, 20, 26, 52, 98] {
        let mut bad = BELT.to_vec();
        bad[index] ^= 1;
        assert!(hub.dispatch(from, &bad).is_err());
    }
    hub.members.get_mut(&from).unwrap().changes = None;
    assert!(hub.dispatch(from, BELT).is_err());
    assert!(owner.delivery.rx.is_empty() && neighbor.delivery.rx.is_empty());
    Ok(())
}

/// Suppresses corrections while reserved and retries only a complete private pair.
///
/// # Errors
///
/// Propagates admission, reservation, routing and response errors.
///
/// # Panics
///
/// Fails on partial delivery, a lost retry, an imported attribute or mod data replay.
#[test]
fn hotbar_reservations() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (from, mut owner) = member(&mut hub, "Alice", 0, 100.)?;
    hub.items.settlements.insert(from);
    hub.dispatch(from, BELT)?;
    assert!(owner.delivery.rx.is_empty());
    hub.items.settlements.remove(&from);
    let tx = hub.members[&from].mailbox.tx.clone();
    let permits = tx
        .try_reserve_many(tx.max_capacity() - 1)
        .map_err(|_| Error::Length)?;
    assert!(matches!(hub.dispatch(from, BELT), Err(Error::Length)));
    assert!(owner.delivery.rx.is_empty());
    drop(permits);
    let mut changed = BELT.to_vec();
    changed[182..].copy_from_slice(&12345_f64.to_be_bytes());
    let inventory = &hub.members[&from].inventory.as_ref().unwrap().1;
    let before = inventory.to_character()?;
    hub.dispatch(from, &changed)?;
    for id in [17, 18] {
        assert!(
            owner
                .delivery
                .rx
                .try_recv()?
                .body
                .starts_with(&[0x86, 0, id])
        );
    }
    assert_eq!(
        hub.members[&from]
            .inventory
            .as_ref()
            .unwrap()
            .1
            .to_character()?,
        before
    );
    assert!(owner.delivery.rx.is_empty());
    Ok(())
}
