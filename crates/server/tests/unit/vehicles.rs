//! Startup validation against the actual embedded vehicle catalog.

use super::*;
use crate::test_registry::registry;

/// Opens a reset with a single character and initializes the vehicle tables.
///
/// # Errors
///
/// Propagates schema, catalog and initialization failures.
///
/// # Panics
///
/// Fails if a new reset invents any vehicles.
fn database() -> anyhow::Result<Connection> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
         CREATE TABLE characters(player_id INTEGER,reset_id INTEGER,slot INTEGER,
             PRIMARY KEY(player_id,reset_id,slot)) STRICT;
         INSERT INTO characters VALUES(99,17,0);",
    )?;
    assert!(load(&db, 17, registry().vehicles.clone())?.is_empty());
    Ok(db)
}

/// Restricts newly created vehicle tables to valid client map indices.
///
/// # Errors
///
/// Propagates initialization, insertion and restoration failures for the final valid ID.
///
/// # Panics
///
/// Fails if SQLite accepts the map capacity as an ID or the last valid ID is lost.
#[test]
fn vehicle_id_limit_in_new_schema() -> anyhow::Result<()> {
    let db = database()?;
    let insert = "INSERT INTO vehicle_instances VALUES(17,?1,'CarNormal',11,12,0,NULL)";
    db.execute(insert, [32766])?;
    assert!(db.execute(insert, [32767]).is_err());
    let cars = load(&db, 17, registry().vehicles.clone())?;
    assert_eq!(cars.get(32766).unwrap().model(), "CarNormal");
    Ok(())
}

/// Rechecks IDs even when the previous table definition permits the map capacity.
///
/// # Errors
///
/// Propagates legacy schema setup, valid restoration and verification query failures.
///
/// # Panics
///
/// Fails if restoration accepts ID 32767, rewrites it or loses the final valid ID.
#[test]
fn vehicle_id_limit_in_legacy_schema() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE characters(player_id INTEGER,reset_id INTEGER,slot INTEGER,
             PRIMARY KEY(player_id,reset_id,slot)) STRICT;
         CREATE TABLE vehicle_instances(
             reset_id INTEGER NOT NULL,
             vehicle_id INTEGER NOT NULL CHECK(vehicle_id BETWEEN 0 AND 32767),
             model TEXT NOT NULL, x REAL NOT NULL, y REAL NOT NULL, z REAL NOT NULL,
             towing_id INTEGER, PRIMARY KEY(reset_id,vehicle_id)
         ) STRICT;
         INSERT INTO vehicle_instances VALUES(17,32766,'CarNormal',11,12,0,NULL);
         INSERT INTO vehicle_instances VALUES(18,32767,'CarNormal',11,12,0,NULL);",
    )?;
    let models = registry().vehicles.clone();
    let cars = load(&db, 17, models.clone())?;
    assert_eq!(cars.get(32766).unwrap().model(), "CarNormal");
    assert!(matches!(
        load(&db, 18, models),
        Err(error) if error.downcast_ref() == Some(&world::vehicles::Error::Instance)
    ));
    let id: i16 = db.query_row(
        "SELECT vehicle_id FROM vehicle_instances WHERE reset_id=18",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(id, 32767);
    Ok(())
}

/// Restores script-specific parts and passengers independently across world resets.
///
/// # Errors
///
/// Propagates startup and database errors.
///
/// # Panics
///
/// Fails if a trailer acquires an engine, a passenger migrates or an ID changes.
#[test]
fn vehicle_state_survives_reload_by_reset() -> anyhow::Result<()> {
    let db = database()?;
    db.execute_batch(
        "INSERT INTO vehicle_instances VALUES(17,5,'CarNormal',110.5,123.5,0,NULL);
         INSERT INTO vehicle_instances VALUES(18,5,'Trailer',202,202,0,NULL);
         INSERT INTO vehicle_conditions VALUES(17,5,'Engine',68);
         INSERT INTO vehicle_conditions VALUES(18,5,'TrailerTrunk',72);
         INSERT INTO vehicle_seats VALUES(17,5,'RearLeft',99,0);",
    )?;
    let models = registry().vehicles.clone();
    let cars = load(&db, 17, models.clone())?;
    let trailers = load(&db, 18, models.clone())?;
    assert_eq!(cars.get(5).unwrap().position(), [110.5, 123.5, 0.0]);
    assert_eq!(cars.get(5).unwrap().model(), "CarNormal");
    assert_eq!(cars.condition(5, "Engine"), Some(68));
    assert_eq!(cars.occupant(5, "RearLeft"), Some(PlayerId(99)));
    assert_eq!(trailers.condition(5, "Engine"), None);
    assert_eq!(trailers.occupant(5, "RearLeft"), None);
    assert_eq!(trailers.condition(5, "TrailerTrunk"), Some(72));
    assert_eq!(load(&db, 17, models)?.condition(5, "Engine"), Some(68));
    Ok(())
}

/// Restores only explicit ground-level wrecks in the selected reset.
///
/// # Errors
///
/// Propagates valid schema, insertion and restoration failures.
///
/// # Panics
///
/// Fails if a model, position or wreck field changes or a bare instance is indexed.
#[test]
fn wreck_state_survives_reload_by_reset() -> anyhow::Result<()> {
    let db = database()?;
    db.execute_batch(
        "INSERT INTO vehicle_instances VALUES(17,5,'SUVBurnt',15.25,8.75,0,NULL);
         INSERT INTO vehicle_instances VALUES(17,6,'PickupSpecialBurnt',9,10,0,NULL);
         INSERT INTO vehicle_instances VALUES(18,5,'PickupSpecialBurnt',16,40,0,NULL);
         INSERT INTO vehicle_wrecks VALUES(17,5,0.6,0.8,0.1,0.2,0.3,101,202);
         INSERT INTO vehicle_wrecks VALUES(18,5,0,1,1,0,1,0,2147483647);",
    )?;
    let models = registry().vehicles.clone();
    let first = load(&db, 17, models.clone())?;
    assert_eq!(first.wreck(6), None);
    assert_eq!(first.get(6).unwrap().model(), "PickupSpecialBurnt");
    let mut same_chunk = first.wrecks_at([1, 1]);
    let (id, owner, state) = same_chunk.next().unwrap();
    assert_eq!(id, 5);
    assert_eq!(owner.model(), "SUVBurnt");
    assert_eq!(owner.position(), [15.25, 8.75, 0.0]);
    assert_eq!(state.rotation, [0.6, 0.8]);
    assert_eq!(state.color, [0.1, 0.2, 0.3]);
    assert_eq!((state.key_id, state.mechanical_id), (101, 202));
    assert!(same_chunk.next().is_none());
    let second = load(&db, 18, models.clone())?;
    assert_eq!(second.wrecks_at([1, 1]).count(), 0);
    let (id, owner, other) = second.wrecks_at([2, 5]).next().unwrap();
    assert_eq!(id, 5);
    assert_eq!(owner.model(), "PickupSpecialBurnt");
    assert_eq!(other.mechanical_id, i32::MAX);
    assert_eq!(load(&db, 17, models)?.wreck(5), Some(state));
    Ok(())
}

/// Rechecks damaged wreck rows even when earlier SQL constraints were disabled.
///
/// # Errors
///
/// Propagates valid setup, corruption injection and reset loading failures.
///
/// # Panics
///
/// Fails if an invalid row is accepted, silently skipped or changes another reset.
#[test]
fn wreck_loader_rejects_invalid_rows_and_orphans() -> anyhow::Result<()> {
    let db = database()?;
    db.execute_batch(
        "INSERT INTO vehicle_instances VALUES(17,5,'SUVBurnt',1,2,0,NULL);
         INSERT INTO vehicle_instances VALUES(18,6,'SUVBurnt',1,2,0,NULL);
         INSERT INTO vehicle_wrecks VALUES(17,5,0,1,0,1,0,1,2);",
    )?;
    assert!(db.execute("UPDATE vehicle_wrecks SET qw=0", []).is_err());
    assert!(
        db.execute("UPDATE vehicle_wrecks SET vehicle_id=6", [])
            .is_err()
    );
    db.execute_batch("PRAGMA foreign_keys=OFF; PRAGMA ignore_check_constraints=ON;")?;
    let models = registry().vehicles.clone();
    for sql in [
        "UPDATE vehicle_wrecks SET vehicle_id=6",
        "UPDATE vehicle_wrecks SET vehicle_id=32767",
        "UPDATE vehicle_instances SET model='CarNormal' WHERE reset_id=17",
        "UPDATE vehicle_instances SET z=1e-100 WHERE reset_id=17",
        "UPDATE vehicle_wrecks SET qw=0.5",
        "UPDATE vehicle_wrecks SET qy=1e999",
        "UPDATE vehicle_wrecks SET hue=1.000000001",
        "UPDATE vehicle_wrecks SET saturation=-1e-100",
        "UPDATE vehicle_wrecks SET value=1e999",
        "UPDATE vehicle_wrecks SET key_id=-1",
        "UPDATE vehicle_wrecks SET mechanical_id=2147483648",
    ] {
        db.execute(sql, [])?;
        assert!(load(&db, 17, models.clone()).is_err(), "{sql}");
        db.execute_batch(
            "UPDATE vehicle_instances SET model='SUVBurnt',z=0 WHERE reset_id=17;
             UPDATE vehicle_wrecks SET vehicle_id=5,qy=0,qw=1,hue=0,saturation=1,value=0,key_id=1,mechanical_id=2;",
        )?;
    }
    assert_eq!(load(&db, 18, models)?.wreck(6), None);
    Ok(())
}

/// Malformed or unsupported stored state aborts startup without rewriting the row.
///
/// # Errors
///
/// Propagates valid setup and rollback failures.
///
/// # Panics
///
/// Fails if a forged model, owner, tow link or part escapes validation.
#[test]
fn vehicle_loader_rejects_mismatched_names_and_links() -> anyhow::Result<()> {
    let db = database()?;
    let models = registry().vehicles.clone();
    db.execute_batch(
        "INSERT INTO vehicle_instances VALUES(17,5,'CarNormal',11,12,0,NULL);
         PRAGMA foreign_keys=OFF;
         PRAGMA ignore_check_constraints=ON;",
    )?;
    for invalid in [
        "UPDATE vehicle_instances SET model='Base.CarNormal'",
        "UPDATE vehicle_instances SET vehicle_id=-1",
        "UPDATE vehicle_instances SET towing_id=7",
        "UPDATE vehicle_instances SET y=65536",
        "INSERT INTO vehicle_conditions VALUES(17,5,'TrailerTrunk',80)",
        "INSERT INTO vehicle_conditions VALUES(17,9,'Engine',80)",
        "INSERT INTO vehicle_conditions VALUES(17,5,'Engine',101)",
        "INSERT INTO vehicle_seats VALUES(17,5,'MiddleLeft',99,0)",
        "INSERT INTO vehicle_seats VALUES(17,5,'RearRight',12,0)",
    ] {
        db.execute(invalid, [])?;
        assert!(load(&db, 17, models.clone()).is_err(), "{invalid}");
        assert!(load(&db, 17, models.clone()).is_err(), "unexpected repair");
        db.execute_batch(
            "DELETE FROM vehicle_seats;
             DELETE FROM vehicle_conditions;
             UPDATE vehicle_instances SET vehicle_id=5,model='CarNormal',y=12,towing_id=NULL;",
        )?;
    }
    Ok(())
}
