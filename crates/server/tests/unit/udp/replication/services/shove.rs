//! Authenticated read-only checks for a shove with no target.

use super::*;
use protocol::{
    character::Clothing,
    equipment::{Hand, ItemId},
};

/// Stock primary-slot collision check with no candidates.
const CHECK: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/services/173-solo-shove.bin");
/// Stock single-square miss with a relocated destination.
const MISS: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/services/152-solo-shove.bin");

/// Preserves the recorded secondary rag, player state and empty delivery queues.
///
/// # Errors
///
/// Propagates fixture setup, inventory and supported report failures.
///
/// # Panics
///
/// Fails on an unauthorized owner, occupied primary, replay after departure
/// or any delivery or item change caused by a report.
#[test]
fn empty_shove_owner_and_hands() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "Alice", 0, 100.0)?;
    let (b, bob) = member(&mut hub, "Bob", 4, 101.0)?;
    let mut definitions = Definitions::default();
    definitions.register_plain("RippedSheets", 3771, 100)?;
    let rag = ItemId(2332);
    let (_, inventory) = hub.members.get_mut(&a).unwrap().inventory.as_mut().unwrap();
    inventory.insert(Clothing::loot(rag, "RippedSheets", &definitions)?)?;
    inventory.equip(rag, Hand::Secondary)?;
    for body in [CHECK, MISS] {
        hub.dispatch(a, body)?;
        assert!(hub.dispatch(b, body).is_err());
    }
    let (_, inventory) = hub.members.get_mut(&a).unwrap().inventory.as_mut().unwrap();
    assert_eq!(inventory.hand_ids(), [None, Some(rag)]);
    inventory.equip(rag, Hand::Primary)?;
    for body in [CHECK, MISS] {
        assert!(hub.dispatch(a, body).is_err());
    }
    for viewer in [alice, bob] {
        assert!(viewer.delivery.rx.is_empty());
        assert!(viewer.delivery.effects_rx.is_empty());
    }
    hub.leave(a);
    assert!(hub.dispatch(a, MISS).is_err());
    Ok(())
}

/// Checks the rate budget and rejects a spoofed wielder or remote square.
///
/// # Errors
///
/// Propagates fixture setup and legitimate report failures.
///
/// # Panics
///
/// Fails on mismatched nested identity, an invalid square or unbounded reports.
#[test]
fn empty_shove_identity_range_and_budget() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "Alice", 0, 100.0)?;
    let mut forged = MISS.to_vec();
    forged[15] = 4;
    assert!(hub.dispatch(a, &forged).is_err());
    for (offset, value) in [(82, 177.0_f32), (86, -1.0), (90, 1.0)] {
        let mut distant = MISS.to_vec();
        distant[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        assert!(hub.dispatch(a, &distant).is_err());
    }
    for _ in 0..4 {
        hub.dispatch(a, MISS)?;
    }
    assert!(hub.dispatch(a, CHECK).is_err());
    Ok(())
}
