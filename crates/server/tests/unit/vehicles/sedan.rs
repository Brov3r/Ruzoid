//! Installation, restart and conflict checks against an isolated world.

use super::*;
use world::vehicles::geometry::MULDRAUGH_POSITION;

/// Creates a world with the normal inventory reservation table and wrecks.
///
/// # Errors
///
/// Propagates schema, catalog or installation failures.
fn world() -> anyhow::Result<(Connection, Fleet, Bindings)> {
    let db = Connection::open_in_memory()?;
    crate::profiles::initialize(&db)?;
    let registry = crate::test_registry::registry();
    let fleet = crate::vehicles::load(&db, 17, registry.vehicles.clone())?;
    let parts = bindings(registry.dictionary().items)?;
    Ok((db, fleet, parts))
}

/// A new connection can restore the same car and its complete, exclusive item interval.
///
/// # Errors
///
/// Propagates unexpected database or validation failures.
#[test]
fn vehicle_and_component_identity_survive_pose_checkpoint() -> anyhow::Result<()> {
    let (db, fleet, parts) = world()?;
    crate::profiles::reserve(&db, 17, ItemId(2))?;
    let mut car = load(&db, 17, &fleet, &parts, Some(MULDRAUGH_POSITION))?.unwrap();
    assert_eq!(car.first, ItemId(3));
    assert!(car.model().hotwired);
    assert!(!car.model().engine_running);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM temp.inventory_ids WHERE reset_id=17",
            [],
            |row| row.get::<_, i64>(0)
        )?,
        42
    );
    car.charge = 0.975;
    car.pose = Drive::parked([1200., 3400.], [0., 1.]).unwrap();
    let tx = db.unchecked_transaction()?;
    assert!(car.save(&tx, 18).is_err());
    car.save(&tx, 17)?;
    tx.commit()?;
    assert!(load(&db, 17, &fleet, &parts, Some(MULDRAUGH_POSITION)).is_err());
    db.execute("DELETE FROM temp.inventory_ids WHERE reset_id=17", [])?;
    assert_eq!(
        load(&db, 17, &fleet, &parts, Some(MULDRAUGH_POSITION))?,
        Some(car)
    );
    db.execute("UPDATE road_sedans SET qy=0,qw=0 WHERE reset_id=17", [])?;
    db.execute("DELETE FROM temp.inventory_ids WHERE reset_id=17", [])?;
    assert!(load(&db, 17, &fleet, &parts, Some(MULDRAUGH_POSITION)).is_err());
    Ok(())
}

/// Existing parking occupancy prevents seeding without reserving any new items.
///
/// # Errors
///
/// Propagates unexpected database or validation failures.
#[test]
fn existing_vehicles_keep_the_parking_space() -> anyhow::Result<()> {
    let (db, fleet, parts) = world()?;
    let [x, y, z] = MULDRAUGH_POSITION;
    db.execute("INSERT INTO vehicle_instances(reset_id,vehicle_id,model,x,y,z) VALUES (17,32766,'Base.CarNormal',?1,?2,?3)",params![x,y,z])?;
    assert_eq!(
        load(&db, 17, &fleet, &parts, Some(MULDRAUGH_POSITION))?,
        None
    );
    crate::profiles::reserve(&db, 17, ItemId(1))?;
    Ok(())
}

/// Checks custom parking, missing road data and the priority of a durable car.
///
/// # Errors
///
/// Propagates unexpected schema, reservation or startup failures.
///
/// # Panics
///
/// Fails if a new reset installs a car at an unchecked or unrelated road site.
#[test]
fn configured_parking_and_saved_vehicle() -> anyhow::Result<()> {
    let (db, fleet, parts) = world()?;
    assert_eq!(load(&db, 17, &fleet, &parts, None)?, None);
    let initial = world::vehicles::geometry::parking_near([1299, 7382, 0]);
    assert_eq!(initial, Some([1299.5, 7382.125, 0.]));
    let car = load(&db, 17, &fleet, &parts, initial)?.unwrap();
    let xy: [f32; 2] =
        db.query_row("SELECT x,y FROM road_sedans WHERE reset_id=17", [], |row| {
            Ok([row.get(0)?, row.get(1)?])
        })?;
    assert_eq!(xy, [1299.5, 7382.125]);
    db.execute("DELETE FROM temp.inventory_ids WHERE reset_id=17", [])?;
    assert_eq!(load(&db, 17, &fleet, &parts, None)?, Some(car));
    Ok(())
}
