//! Selection, treatment and generation checks for floor blood projections.

use super::*;
use crate::udp::replication::{Presence, Viewer};
use protocol::{
    character::{self, Clothing, Definitions},
    connected::{Appearance, OnlineId},
    create::CreatePlayer,
    equipment::ApplyBandage,
};
use world::simulation::{PlayerId, SessionId};

/// One verified unobstructed indoor floor and a fractional character position.
const ROOM: [f32; 3] = [10770.25, 10271.75, 0.0];

/// Returns an uninjured barefoot profile and its matching item definitions.
///
/// # Errors
///
/// Propagates initialization, fixture and save errors.
fn profile() -> anyhow::Result<(Inventory, Definitions)> {
    let mut request = CreatePlayer::decode(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/create-player.bin"
    )))?;
    request.worn.clear();
    let (_, mut defs) = crate::wardrobe::starter()?;
    defs.register_plain("RippedSheets", 3771, 100)?;
    let bytes = character::initial(&request, ROOM, &defs)?;
    Ok((Inventory::from_character(&bytes, &defs)?, defs))
}

/// Registers `inventory` with `defs` under `id` at `position` in `hub`.
///
/// Returns the session and its receiving endpoint.
///
/// # Errors
///
/// Propagates a save or public appearance failure.
fn enter(
    hub: &mut Hub,
    id: u8,
    position: [f32; 3],
    inventory: Inventory,
    defs: &Definitions,
) -> anyhow::Result<(SessionId, Viewer)> {
    let session = SessionId(100 + u64::from(id));
    let (mut presence, viewer) = Presence::pair(
        OnlineId(i16::from(id)),
        "Survivor",
        13,
        Appearance::from_character(&inventory.to_character()?, defs)?,
        8,
    );
    presence.inventory = Some((PlayerId(1 + i64::from(id)), inventory));
    hub.enter(session, position, presence);
    Ok((session, viewer))
}

/// Verifies severity and dressing against actual serialized glass wounds.
///
/// # Errors
///
/// Propagates fixture, injury, dressing or save validation errors.
///
/// # Panics
///
/// Fails if a lone scratch, dormant bleeding timer or covered wound qualifies.
#[test]
fn exposed_wounds() -> anyhow::Result<()> {
    let (healthy, defs) = profile()?;
    assert_eq!(score(&healthy), None);
    let one = healthy.with_window_wound(3, false, 16.0, 2.0)?;
    assert_eq!(score(&one), None);
    let foot = healthy.with_foot_wound(15, 16.0, 3.8)?;
    assert_eq!(score(&foot), None);
    assert_eq!(score(&foot.with_foot_wound(16, 16.0, 3.8)?), Some(4));
    let mut both = one.with_foot_wound(15, 16.0, 3.8)?;
    assert_eq!(score(&both), Some(5));
    let apply = ApplyBandage::decode(
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../protocol/tests/fixtures/equipment/apply-bandage.bin"
        )),
        OnlineId(0),
    )?;
    both.insert(Clothing::loot(apply.item, "RippedSheets", &defs)?)?;
    let dressed = both.with_rag(apply, 2.75)?;
    let restored = Inventory::from_character(&dressed.to_character()?, &defs)?;
    assert_eq!(score(&restored), None);
    Ok(())
}

/// Checks both outer draws and the exclusive bounds for the two stain families.
///
/// # Panics
///
/// Fails on an extra call, an incorrect random bound or an invalid type.
#[test]
fn stain_draws() {
    let mut draws = [(20, 7), (20, 1)].into_iter();
    assert_eq!(
        stain(4, &mut |bound| {
            let (expected, value) = draws.next().unwrap();
            assert_eq!(bound, expected);
            value
        }),
        None
    );
    let mut draws = [(20, 7), (20, 0), (14, 1), (50, 0), (20, 19)].into_iter();
    assert_eq!(
        stain(4, &mut |bound| {
            let (expected, value) = draws.next().unwrap();
            assert_eq!(bound, expected);
            value
        }),
        Some(19)
    );
    let mut draws = [(20, 6), (20, 0), (14, 0), (8, 7)].into_iter();
    assert_eq!(
        stain(4, &mut |bound| {
            let (expected, value) = draws.next().unwrap();
            assert_eq!(bound, expected);
            value
        }),
        Some(7)
    );
}

/// Checks owner and nearby deliveries, range, authority and exclusion of busy sessions.
///
/// # Errors
///
/// Propagates fixture, injury and missing delivery errors.
///
/// # Panics
///
/// Fails if an invalid source draws a type, marks escape visibility or state changes.
#[test]
fn authenticated_floor_delivery() -> anyhow::Result<()> {
    let (healthy, defs) = profile()?;
    let injured = healthy
        .with_window_wound(3, false, 16.0, 2.0)?
        .with_foot_wound(15, 16.0, 3.8)?;
    let before = injured.to_character()?;
    let mut hub = Hub::default();
    let (session, mut owner) = enter(&mut hub, 0, ROOM, injured, &defs)?;
    let (_, mut near) = enter(&mut hub, 4, [10771.0, ROOM[1], 0.0], healthy.clone(), &defs)?;
    let (_, far) = enter(&mut hub, 8, [100.0, 100.0, 0.0], healthy, &defs)?;
    hub.floor_blood(|_| 0);
    let expected = Response::Stain {
        position: ROOM,
        kind: 0,
        square: [10770.0, 10271.0, 0.0],
    }
    .encode()?;
    let own = owner.delivery.effects_rx.try_recv()?;
    let peer = near.delivery.effects_rx.try_recv()?;
    assert_eq!(&*own.body, expected);
    assert_eq!(own.mode, Mode::Reliable);
    assert_eq!(peer.mode, Mode::Reliable);
    assert_eq!(own.subject, None);
    assert_eq!(peer.subject, Some((OnlineId(0), session)));
    assert!(std::sync::Arc::ptr_eq(&own.body, &peer.body));
    assert!(far.delivery.effects_rx.is_empty());
    hub.items.settlements.insert(session);
    hub.floor_blood(|_| panic!("pending transfer"));
    hub.items.settlements.remove(&session);
    for position in [
        [100.0, 100.0, 0.0],
        [ROOM[0], ROOM[1], 0.1],
        [11307.0, 6668.0, 0.0],
    ] {
        hub.members.get_mut(&session).unwrap().position = position;
        hub.floor_blood(|_| panic!("unverified floor"));
    }
    let actor = hub.members.get_mut(&session).unwrap();
    actor.position = ROOM;
    actor.running = true;
    hub.floor_blood(|_| panic!("running"));
    let actor = hub.members.get_mut(&session).unwrap();
    actor.running = false;
    actor.mailbox.aimed = true;
    hub.floor_blood(|_| panic!("aiming"));
    let actor = hub.members.get_mut(&session).unwrap();
    actor.mailbox.aimed = false;
    actor.changes = None;
    assert_eq!(actor.inventory.as_ref().unwrap().1.to_character()?, before);
    hub.floor_blood(|_| panic!("retired generation"));
    assert!(owner.delivery.effects_rx.is_empty());
    assert!(near.delivery.effects_rx.is_empty());
    Ok(())
}
