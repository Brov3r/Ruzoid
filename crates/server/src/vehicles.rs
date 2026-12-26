//! Build 42.23.0 script bindings and reset-scoped vehicle restoration.
//!
//! These records belong to the server's own database. They never substitute
//! for a complete client vehicle save, and network requests cannot create them.

pub(crate) mod sedan;
use anyhow::{Context, ensure};
use rusqlite::Connection;
use std::sync::Arc;
use world::{
    simulation::PlayerId,
    vehicles::{Catalog, Fleet, Wreck},
};

/// Reads at most `limit` declared names from the verified `db` for `kind`.
///
/// # Errors
///
/// Rejects SQL errors, invalid names and mismatched Build 42.23.0 counts.
fn names(db: &Connection, kind: &str, limit: u16) -> anyhow::Result<Vec<String>> {
    let names = db
        .prepare(
            "SELECT CASE WHEN length(CAST(name AS BLOB)) BETWEEN 1 AND 64 THEN name END
         FROM catalog WHERE kind=?1 ORDER BY name LIMIT ?2",
        )?
        .query_map((kind, u32::from(limit) + 1), |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    ensure!(names.len() == usize::from(limit), "unexpected {kind} count");
    Ok(names)
}

/// Builds the compact, name-based model index from the embedded `db`.
///
/// # Errors
///
/// Refuses mismatched counts, malformed component declarations, unknown or
/// duplicate references and passenger places without a matching seat part.
pub(crate) fn catalog(db: &Connection) -> anyhow::Result<Catalog> {
    let parts = names(db, "vehicle_part", 56)?;
    let seats = names(db, "vehicle_passenger", 6)?;
    let mut catalog = Catalog::new(&parts, &seats)?;
    let mut components = db.prepare(
        "SELECT CASE WHEN part.type='text' AND length(CAST(part.value AS BLOB)) BETWEEN 1 AND 64
                THEN part.value END
         FROM catalog AS c, json_each(c.properties,?2) AS part
         WHERE c.kind='vehicle' AND c.name=?1 LIMIT 65",
    )?;
    let mut members = |name: &str, key: &str| {
        components
            .query_map((name, key), |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()
    };
    let mut counts = (0, 0);
    for model in names(db, "vehicle", 241)? {
        let parts = members(&model, "$.part")?;
        let seats = members(&model, "$.passenger")?;
        catalog
            .register(&model, &parts, &seats)
            .with_context(|| format!("invalid vehicle model {model}"))?;
        counts.0 += parts.len();
        counts.1 += seats.len();
    }
    ensure!(counts == (7990, 380), "vehicle declaration counts changed");
    Ok(catalog)
}

/// Restores parked instances from `db` for the current `reset` and shared `models`.
///
/// A blocking worker validates one consistent snapshot before the tick starts.
/// Static state requires a separate wreck record. No tow links are supported yet.
///
/// # Errors
///
/// Refuses malformed rows, absent owners, dangling components, duplicate or
/// invalid IDs, invalid positions, unsupported wrecks and tow links. Rolls back
/// schema creation and drops the private fleet on failure.
pub(crate) fn load(db: &Connection, reset: i32, models: Arc<Catalog>) -> anyhow::Result<Fleet> {
    let tx = db.unchecked_transaction()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS vehicle_instances(
            reset_id INTEGER NOT NULL,
            vehicle_id INTEGER NOT NULL CHECK(vehicle_id BETWEEN 0 AND 32766),
            model TEXT NOT NULL CHECK(length(model) BETWEEN 1 AND 64),
            x REAL NOT NULL CHECK(x>=0 AND x<65536),
            y REAL NOT NULL CHECK(y>=0 AND y<65536),
            z REAL NOT NULL CHECK(z BETWEEN -32 AND 31),
            towing_id INTEGER CHECK(towing_id IS NULL),
            PRIMARY KEY(reset_id,vehicle_id)
        ) STRICT;
        CREATE TABLE IF NOT EXISTS vehicle_wrecks(
            reset_id INTEGER NOT NULL,
            vehicle_id INTEGER NOT NULL CHECK(vehicle_id BETWEEN 0 AND 32766),
            qy REAL NOT NULL CHECK(qy BETWEEN -1 AND 1),
            qw REAL NOT NULL CHECK(qw BETWEEN -1 AND 1),
            hue REAL NOT NULL CHECK(hue BETWEEN 0 AND 1),
            saturation REAL NOT NULL CHECK(saturation BETWEEN 0 AND 1),
            value REAL NOT NULL CHECK(value BETWEEN 0 AND 1),
            key_id INTEGER NOT NULL CHECK(key_id BETWEEN 0 AND 2147483647),
            mechanical_id INTEGER NOT NULL CHECK(mechanical_id BETWEEN 0 AND 2147483647),
            CHECK(abs(qy*qy+qw*qw-1)<=0.00001),
            PRIMARY KEY(reset_id,vehicle_id),
            FOREIGN KEY(reset_id,vehicle_id) REFERENCES vehicle_instances(reset_id,vehicle_id)
        ) STRICT;
        CREATE TABLE IF NOT EXISTS vehicle_conditions(
            reset_id INTEGER NOT NULL,
            vehicle_id INTEGER NOT NULL,
            part TEXT NOT NULL CHECK(length(part) BETWEEN 1 AND 64),
            condition INTEGER NOT NULL CHECK(condition BETWEEN 0 AND 100),
            PRIMARY KEY(reset_id,vehicle_id,part),
            FOREIGN KEY(reset_id,vehicle_id) REFERENCES vehicle_instances(reset_id,vehicle_id)
        ) STRICT;
        CREATE TABLE IF NOT EXISTS vehicle_seats(
            reset_id INTEGER NOT NULL,
            vehicle_id INTEGER NOT NULL,
            seat TEXT NOT NULL CHECK(length(seat) BETWEEN 1 AND 64),
            player_id INTEGER NOT NULL,
            slot INTEGER NOT NULL DEFAULT 0 CHECK(slot=0),
            PRIMARY KEY(reset_id,vehicle_id,seat),
            UNIQUE(reset_id,player_id),
            FOREIGN KEY(reset_id,vehicle_id) REFERENCES vehicle_instances(reset_id,vehicle_id),
            FOREIGN KEY(player_id,reset_id,slot) REFERENCES characters(player_id,reset_id,slot)
        ) STRICT;",
    )?;
    let mut fleet = Fleet::new(models);
    {
        let mut query = tx.prepare(
            "SELECT vehicle_id, CASE WHEN length(CAST(model AS BLOB)) BETWEEN 1 AND 64 THEN model END,
                    x,y,z,towing_id FROM vehicle_instances WHERE reset_id=?1",
        )?;
        let mut rows = query.query([reset])?;
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            let model: String = row.get(1)?;
            let position = [row.get(2)?, row.get(3)?, row.get(4)?];
            ensure!(
                row.get::<_, Option<i16>>(5)?.is_none(),
                "unsupported tow link for vehicle {id}"
            );
            fleet
                .restore(id, &model, position)
                .with_context(|| format!("restore vehicle {id}"))?;
        }
    }
    {
        let mut query = tx.prepare(
            "SELECT vehicle_id, CASE WHEN length(CAST(part AS BLOB)) BETWEEN 1 AND 64 THEN part END,
                    condition FROM vehicle_conditions WHERE reset_id=?1",
        )?;
        let mut rows = query.query([reset])?;
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            fleet
                .set_condition(id, &row.get::<_, String>(1)?, row.get(2)?)
                .with_context(|| format!("restore part on vehicle {id}"))?;
        }
    }
    {
        let mut query = tx.prepare(
            "SELECT s.vehicle_id, CASE WHEN length(CAST(s.seat AS BLOB)) BETWEEN 1 AND 64 THEN s.seat END,
                    c.player_id FROM vehicle_seats s LEFT JOIN characters c
                    ON c.player_id=s.player_id AND c.reset_id=s.reset_id AND c.slot=s.slot AND s.slot=0
             WHERE s.reset_id=?1",
        )?;
        let mut rows = query.query([reset])?;
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            fleet
                .seat(id, &row.get::<_, String>(1)?, PlayerId(row.get(2)?))
                .with_context(|| format!("restore passenger on vehicle {id}"))?;
        }
    }
    {
        let mut query = tx.prepare(
            "SELECT w.vehicle_id,w.qy,w.qw,w.hue,w.saturation,w.value,w.key_id,w.mechanical_id,v.z
             FROM vehicle_wrecks w LEFT JOIN vehicle_instances v
             ON v.reset_id=w.reset_id AND v.vehicle_id=w.vehicle_id
             WHERE w.reset_id=?1 ORDER BY w.vehicle_id",
        )?;
        let mut rows = query.query([reset])?;
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            // Check SQLite precision before conversion can round a bad value into range.
            ensure!(
                row.get::<_, Option<f64>>(8)? == Some(0.0),
                "invalid wreck owner or floor for vehicle {id}"
            );
            let component = |column: usize, min: f64| -> anyhow::Result<f32> {
                ensure!(
                    (min..=1.0).contains(&row.get::<_, f64>(column)?),
                    "invalid wreck component for vehicle {id}"
                );
                Ok(row.get(column)?)
            };
            let wreck = Wreck {
                rotation: [component(1, -1.0)?, component(2, -1.0)?],
                color: [component(3, 0.0)?, component(4, 0.0)?, component(5, 0.0)?],
                key_id: row.get(6)?,
                mechanical_id: row.get(7)?,
            };
            fleet
                .restore_wreck(id, wreck)
                .with_context(|| format!("restore static wreck {id}"))?;
        }
    }
    tx.commit()?;
    Ok(fleet)
}

#[cfg(test)]
#[path = "../tests/unit/vehicles.rs"]
mod tests;
