//! Reset-scoped installation, instance reservations and pose checkpoints for a CarNormal.

use super::*;
use protocol::{equipment::ItemId, objects::VehicleId, vehicles::car};
use rusqlite::{OptionalExtension, Transaction, params};
use std::collections::HashMap;
use world::vehicles::{driving::Drive, geometry::MULDRAUGH_ROTATION};

/// Every part ordinal has a private instance number, even with no item installed.
const SLOTS: i32 = car::ITEM_SPAN;

/// World dictionary bindings for only the item types used by the installed sedan.
pub(crate) type Bindings = HashMap<&'static str, i16>;

/// Binds the serializer's exact vanilla types to the persistent `items` order.
///
/// # Errors
///
/// Rejects a missing type, foreign namespace or index outside the signed registry.
pub(crate) fn bindings(items: &[String]) -> anyhow::Result<Bindings> {
    car::ITEM_TYPES
        .iter()
        .map(|&name| {
            let short = name
                .strip_prefix("Base.")
                .context("invalid vehicle part namespace")?;
            let index = items
                .iter()
                .position(|v| v == short)
                .with_context(|| format!("unknown vehicle part {name}"))?;
            Ok((name, i16::try_from(index)?))
        })
        .collect()
}

/// Persistent identity and the last committed placement of this world's road vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Saved {
    /// Identifier excluded from all other live and static vehicles.
    pub(crate) id: VehicleId,
    /// First instance in the contiguous reservation for this vehicle's parts.
    pub(crate) first: ItemId,
    /// Authoritative ground position and normalized heading.
    pub(crate) pose: Drive,
    /// Remaining fraction of the installed battery capacity.
    pub(crate) charge: f32,
}

/// Locates the first free interval of part IDs in `tx` for `reset`.
///
/// # Errors
///
/// Rejects corrupt reservations, exhausted positive IDs or storage failure.
fn available(tx: &Transaction<'_>, reset: i32) -> anyhow::Result<ItemId> {
    let mut statement =
        tx.prepare("SELECT item_id FROM temp.inventory_ids WHERE reset_id=?1 ORDER BY item_id")?;
    let mut next = 1_i64;
    let mut rows = statement.query([reset])?;
    while let Some(row) = rows.next()? {
        let id = i64::from(row.get::<_, i32>(0)?);
        if id - next >= i64::from(SLOTS) {
            break;
        }
        next = id + 1;
    }
    let first = ItemId(i32::try_from(next)?);
    first
        .0
        .checked_add(SLOTS - 1)
        .context("vehicle part identities exhausted")?;
    Ok(first)
}

/// Validates or installs a single car on `db` after inventory and `fleet` restoration.
///
/// Uses the verified road center `initial` only for a new world. A missing
/// or occupied site leaves that world without a new car. No ordinary
/// saved vehicle is converted to a running car. All identities and the pose
/// belong to `reset`. Only `bindings` from the active catalog may encode it.
///
/// # Errors
///
/// Rejects malformed or conflicting data, unencodable equipment and SQL failures.
/// The transaction includes all connection-local part reservations.
pub(crate) fn load(
    db: &Connection,
    reset: i32,
    fleet: &Fleet,
    bindings: &Bindings,
    initial: Option<[f32; 3]>,
) -> anyhow::Result<Option<Saved>> {
    let tx = db.unchecked_transaction()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS road_sedans(
        reset_id INTEGER PRIMARY KEY,
        vehicle_id INTEGER NOT NULL CHECK(vehicle_id BETWEEN 0 AND 32766),
        first_item INTEGER NOT NULL CHECK(first_item BETWEEN 1 AND 2147483607),
        x REAL NOT NULL CHECK(x>=4 AND x<65532),
        y REAL NOT NULL CHECK(y>=4 AND y<65532),
        qy REAL NOT NULL CHECK(qy BETWEEN -1 AND 1),
        qw REAL NOT NULL CHECK(qw BETWEEN -1 AND 1),
        charge REAL NOT NULL DEFAULT 1 CHECK(charge BETWEEN 0 AND 1)
    ) STRICT;",
    )?;
    let record = tx
        .query_row(
            "SELECT vehicle_id,first_item,x,y,qy,qw,charge FROM road_sedans WHERE reset_id=?1",
            [reset],
            |r| {
                Ok((
                    r.get::<_, i16>(0)?,
                    r.get::<_, i32>(1)?,
                    [r.get(2)?, r.get(3)?],
                    [r.get(4)?, r.get(5)?],
                    r.get::<_, f32>(6)?,
                ))
            },
        )
        .optional()?;
    let (id, first, position, heading, charge) = if let Some(row) = record {
        row
    } else {
        let Some([x, y, 0.0]) = initial else {
            tx.commit()?;
            tracing::debug!(reset, "no verified road space near primary spawn");
            return Ok(None);
        };
        let [_, qy, _, qw] = MULDRAUGH_ROTATION;
        let blocked: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM vehicle_instances
            WHERE reset_id=?1 AND abs(x-?2)<7 AND abs(y-?3)<7 AND z=0)",
            params![reset, x, y],
            |row| row.get(0),
        )?;
        if blocked {
            tx.commit()?;
            tracing::debug!(reset, "initial sedan parking space is occupied");
            return Ok(None);
        }
        let id = (1..i16::MAX)
            .find(|&n| fleet.get(n).is_none())
            .context("no free sedan identifier")?;
        let first = available(&tx, reset)?.0;
        tx.execute(
            "INSERT INTO road_sedans(reset_id,vehicle_id,first_item,x,y,qy,qw)
            VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![reset, id, first, x, y, qy, qw],
        )?;
        (id, first, [x, y], [qy, qw], 1.)
    };
    ensure!(
        (0..i16::MAX).contains(&id) && fleet.get(id).is_none(),
        "conflicting sedan {id}"
    );
    ensure!(
        first > 0 && first.checked_add(SLOTS - 1).is_some(),
        "invalid installed part range"
    );
    ensure!((0.0..=1.0).contains(&charge), "invalid battery charge");
    let saved = Saved {
        charge,
        id: VehicleId(id),
        first: ItemId(first),
        pose: Drive::parked(position, heading).context("invalid road sedan pose")?,
    };
    saved
        .model()
        .encode_with_charge(|name| bindings.get(name).copied(), saved.charge)
        .context("cannot publish installed sedan")?;
    for ordinal in 0..SLOTS {
        crate::profiles::reserve(&tx, reset, ItemId(first + ordinal))?;
    }
    tx.commit()?;
    Ok(Some(saved))
}

/// Reconstructs constant equipment and saves mutable ground state separately.
impl Saved {
    /// Builds the initial parked profile with no stale occupants or control grants.
    pub(crate) fn model(self) -> car::Car {
        car::Car {
            id: self.id,
            position: self.pose.position(),
            rotation: self.pose.heading(),
            first_item: self.first,
            color: [0.57, 0.42, 0.59],
            key_id: i32::from(self.id.0),
            mechanical_id: i32::from(self.id.0),
            doors_open: [false; 4],
            passengers: [None; 4],
            engine_running: false,
            hotwired: true,
            driver_authority: None,
            fuel: car::FUEL_CAPACITY,
        }
    }

    /// Checkpoints the accepted pose with character positions in `tx` for `reset`.
    ///
    /// # Errors
    ///
    /// Rejects SQL failures or a stale reset, vehicle or part allocation.
    pub(crate) fn save(self, tx: &Transaction<'_>, reset: i32) -> anyhow::Result<()> {
        let [x, y] = self.pose.position();
        let [qy, qw] = self.pose.heading();
        let updated = tx.execute(
            "UPDATE road_sedans SET x=?1,y=?2,qy=?3,qw=?4,charge=?8
            WHERE reset_id=?5 AND vehicle_id=?6 AND first_item=?7",
            params![x, y, qy, qw, reset, self.id.0, self.first.0, self.charge],
        )?;
        ensure!(updated == 1, "lost road sedan {}", self.id.0);
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/vehicles/sedan.rs"]
mod tests;
