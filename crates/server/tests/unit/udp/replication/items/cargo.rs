//! Single-item vehicle transfers from a live client envelope through SQLite.

use super::*;
use crate::vehicles::sedan;
use protocol::objects::VehicleId;
use world::vehicles::driving::Drive;
use world::vehicles::geometry::MULDRAUGH_POSITION;

/// Creates a saved character behind the initial closed trunk.
///
/// # Errors
///
/// Propagates fixture, registration or installation failures.
///
/// # Panics
///
/// Fails if the saved model cannot be installed at the test position.
fn parked() -> anyhow::Result<Scene> {
    let mut scene = Scene::new()?;
    let registry = crate::test_registry::registry();
    let fleet = crate::vehicles::load(&scene.db, 17, registry.vehicles.clone())?;
    let parts = sedan::bindings(registry.dictionary().items)?;
    for item in scene.live().worn_items() {
        profiles::reserve(&scene.db, 17, item.id())?;
    }
    let mut saved = sedan::load(&scene.db, 17, &fleet, &parts, Some(MULDRAUGH_POSITION))?.unwrap();
    assert_eq!(saved.id, VehicleId(1));
    saved.pose = Drive::parked([1200.5, 3400.25], [0., 1.]).unwrap();
    let tx = scene.db.transaction()?;
    saved.save(&tx, 17)?;
    tx.commit()?;
    scene.hub.sedan = Some(super::super::super::Sedan::new(
        saved,
        parts,
        Instant::now(),
    ));
    scene.hub.items.definitions = Some(Arc::new(Scene::new()?.definitions));
    scene.hub.members.get_mut(&OWNER).unwrap().position[1] -= 2.8;
    scene.hub.publish_sedan(Instant::now());
    Ok(scene)
}

/// Binds a captured deposit to the root `item` owned by this test character.
fn deposit(item: ItemId) -> Vec<u8> {
    let mut request =
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/cargo-trunk.bin")
            .to_vec();
    request[11..15].copy_from_slice(&item.0.to_be_bytes());
    request
}

/// Opens the lid as the local character with online ID four.
///
/// # Errors
///
/// Propagates an unexpected rejection of a valid rear approach.
///
/// # Panics
///
/// Requires the captured actor field in the door request.
fn open(scene: &mut Scene) -> anyhow::Result<()> {
    let mut lid =
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/door-open-trunk.bin")
            .to_vec();
    lid[46] = 4;
    scene.hub.dispatch(OWNER, &lid)?;
    Ok(())
}

/// A trunk transfer requires the open lid, saves exactly once and reverses.
///
/// # Errors
///
/// Propagates a failed dispatch, settlement or load.
///
/// # Panics
///
/// Fails on an unauthorized move, lost record or duplicated ownership.
#[test]
fn trunk_round_trip() -> anyhow::Result<()> {
    let mut scene = parked()?;
    let item = scene.item;
    let request = deposit(item);
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    open(&mut scene)?;
    scene.hub.dispatch(OWNER, &request)?;
    assert!(scene.live().get(item).is_some());
    scene.commit()?;
    assert!(scene.live().get(item).is_none());
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    let saved = profiles::cargo_items(&scene.db, 17, VehicleId(1), &scene.definitions)?;
    assert_eq!(saved[0].len(), 1);
    assert_eq!(saved[0][0].id(), item);
    let mut reverse = request.clone();
    reverse[3] = 8;
    reverse[15..32].rotate_left(3);
    scene.hub.dispatch(OWNER, &reverse)?;
    scene.commit()?;
    assert_eq!(
        scene.live().get(item).unwrap().record(),
        saved[0][0].record()
    );
    assert!(
        profiles::cargo_items(&scene.db, 17, VehicleId(1), &scene.definitions)?
            .iter()
            .all(Vec::is_empty)
    );
    Ok(())
}

/// Checks both cabin requests and the glove box's front-row requirement.
///
/// # Errors
///
/// Propagates an unexpected routing or storage error.
///
/// # Panics
///
/// Fails if a passenger cannot transfer, reaches the glove box from the rear,
/// or loses the exact saved instance in a seat or the dashboard.
#[test]
fn cabin_storage_uses_part_and_current_row() -> anyhow::Result<()> {
    for (sample, slot) in [
        (
            include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/cargo-glove.bin"),
            5,
        ),
        (
            include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/cargo-seat.bin"),
            4,
        ),
    ] {
        let mut scene = parked()?;
        let mut request = *sample;
        request[11..15].copy_from_slice(&scene.item.0.to_be_bytes());
        assert!(scene.hub.dispatch(OWNER, &request).is_err());
        let mut door = *include_bytes!(
            "../../../../../../protocol/tests/fixtures/vehicles/door-open-rear.bin"
        );
        door[60] = 1;
        door[70] = 1;
        scene.hub.members.get_mut(&OWNER).unwrap().position = [1201.6, 3399.65, 0.];
        scene.hub.dispatch(OWNER, &door)?;
        let mut board =
            *include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/seat-enter.bin");
        board[4] = 1;
        scene.hub.dispatch(OWNER, &board)?;
        if slot == 5 {
            assert!(scene.hub.dispatch(OWNER, &request).is_err());
        }
        let mut switch =
            *include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/seat-switch.bin");
        switch[4] = 1;
        scene.hub.dispatch(OWNER, &switch)?;
        scene.hub.dispatch(OWNER, &request)?;
        scene.commit()?;
        let cargo = profiles::cargo_items(&scene.db, 17, VehicleId(1), &scene.definitions)?;
        assert_eq!(cargo[slot][0].id(), scene.item);
        assert!(scene.live().get(scene.item).is_none());
    }
    Ok(())
}

/// Closing the lid, losing access or cancelling must leave both owners unchanged.
///
/// # Errors
///
/// Propagates unexpected dispatch and storage errors.
///
/// # Panics
///
/// Fails if a stale proposal reaches the worker or the same reference is accepted twice.
#[test]
fn stale_and_cancelled_trunk_requests() -> anyhow::Result<()> {
    for cancelled in [false, true] {
        let mut scene = parked()?;
        open(&mut scene)?;
        let request = deposit(scene.item);
        let mut forged = request.clone();
        forged[22] += 1;
        assert!(scene.hub.dispatch(OWNER, &forged).is_err());
        scene.hub.dispatch(OWNER, &request)?;
        if cancelled {
            scene.hub.dispatch(OWNER, &[0x86, 0, 120, request[3], 0])?;
        } else {
            scene.hub.members.get_mut(&OWNER).unwrap().position[1] -= 10.;
            let (tx, rx) = mpsc::channel(1);
            scene.expire(&tx);
            assert!(rx.is_empty());
            scene.hub.members.get_mut(&OWNER).unwrap().position[1] += 10.;
        }
        assert!(!scene.hub.items.has_pending(OWNER));
        assert!(scene.hub.dispatch(OWNER, &request).is_err());
        assert!(scene.saved()?.get(scene.item).is_some());
        assert!(scene.hub.items.cargo.iter().all(Vec::is_empty));
    }
    Ok(())
}
