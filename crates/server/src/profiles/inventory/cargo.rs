//! Reset-local CarNormal cargo ownership on the single SQLite worker.

use super::{Clothing, Connection, Definitions, Inventory, PlayerId, Transfer, replace, reserve};
use anyhow::{Context, ensure};
use protocol::{
    objects::VehicleId,
    vehicles::car::{ITEM_SPAN, MAX_CARGO_BYTES},
};
use rusqlite::{OptionalExtension, params};
use std::{collections::HashSet, ops::RangeInclusive};

/// A checked vehicle transfer destination and direction for one inventory edit.
#[derive(Clone, Copy)]
pub(crate) struct Cargo<'a> {
    /// Vehicle identity in the active reset.
    pub(crate) vehicle: VehicleId,
    /// CarNormal script part, 1 for the trunk, 2 through 5 for seats, 6 for the glove box.
    pub(crate) part: i16,
    /// True for moving from the character into the car.
    pub(crate) deposit: bool,
    /// Same dictionary and inventory rules used to admit this character.
    pub(crate) definitions: &'a Definitions,
}

/// Creates empty persistent cargo storage on `db` before the sedan is installed.
///
/// # Errors
///
/// Rejects schema or statement errors without replacing existing contents.
pub(super) fn initialize(db: &Connection) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS vehicle_cargo (
            id INTEGER PRIMARY KEY,
            reset_id INTEGER NOT NULL,
            vehicle_id INTEGER NOT NULL CHECK(vehicle_id BETWEEN 0 AND 32766),
            part INTEGER NOT NULL CHECK(part BETWEEN 1 AND 6),
            item_id INTEGER NOT NULL CHECK(item_id BETWEEN 1 AND 2147483647),
            record BLOB NOT NULL CHECK(length(record) BETWEEN 8 AND 4096),
            UNIQUE(reset_id,item_id)
        ) STRICT;
        CREATE INDEX IF NOT EXISTS cargo_by_vehicle ON vehicle_cargo(reset_id,vehicle_id,part);",
    )?;
    db.prepare("SELECT id,reset_id,vehicle_id,part,item_id,record FROM vehicle_cargo LIMIT 0")?;
    Ok(())
}

/// Returns the installed `vehicle` part ID interval in `reset` on `db`.
///
/// # Errors
///
/// Rejects a missing or substituted vehicle, a corrupt interval or a failed lookup.
fn installed(
    db: &Connection,
    reset: i32,
    vehicle: VehicleId,
) -> anyhow::Result<RangeInclusive<i32>> {
    ensure!((0..i16::MAX).contains(&vehicle.0), "invalid cargo vehicle");
    let first: i32 = db
        .prepare_cached("SELECT first_item FROM road_sedans WHERE reset_id=?1 AND vehicle_id=?2")?
        .query_row(params![reset, vehicle.0], |row| row.get(0))
        .context("missing installed cargo vehicle")?;
    ensure!(first > 0, "invalid sedan part identity");
    Ok(first
        ..=first
            .checked_add(ITEM_SPAN - 1)
            .context("invalid sedan part interval")?)
}

/// Returns the saved sedan's item interval before the active fleet is restored.
///
/// New or unoccupied worlds may have no sedan in `reset`. Only the normal
/// fleet loader will reserve its IDs on `db`. Startup loot must skip them.
///
/// # Errors
///
/// Rejects invalid saved identities or a failed lookup.
pub(super) fn saved_parts(
    db: &Connection,
    reset: i32,
) -> anyhow::Result<Option<RangeInclusive<i32>>> {
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='road_sedans')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(None);
    }
    let vehicle = db
        .query_row(
            "SELECT vehicle_id FROM road_sedans WHERE reset_id=?1",
            [reset],
            |row| row.get::<_, i16>(0),
        )
        .optional()?;
    vehicle
        .map(|id| installed(db, reset, VehicleId(id)))
        .transpose()
}

/// Checks stored `item` metadata and all its identities against `parts`.
///
/// # Errors
///
/// Rejects carried furniture, active flashlights and any installed component.
fn check_item(item: &Clothing, parts: &RangeInclusive<i32>) -> anyhow::Result<()> {
    ensure!(
        item.carton_sprite().is_none()
            && !matches!(item.flashlight(), Some((true, _)))
            && item.ids().all(|id| id.0 > 0 && !parts.contains(&id.0)),
        "unsupported or conflicting cargo item"
    );
    Ok(())
}

/// Loads the six containers of `vehicle` in `reset` from `db` with `definitions`.
///
/// Index zero identifies part 1, the trunk. Parts 2 through 5 contain seat
/// cargo, and part 6 is the glove box. Roots retain insertion order within
/// each part. An installed vehicle with no cargo returns six empty lists.
///
/// # Errors
///
/// Rejects orphaned, corrupt, duplicate or excessive contents and storage errors.
pub(crate) fn cargo_items(
    db: &Connection,
    reset: i32,
    vehicle: VehicleId,
    definitions: &Definitions,
) -> anyhow::Result<[Vec<Clothing>; 6]> {
    let parts = installed(db, reset, vehicle)?;
    let mut result: [Vec<Clothing>; 6] = Default::default();
    let mut ids = HashSet::new();
    let mut remaining = MAX_CARGO_BYTES;
    // Exactly one road sedan can own cargo in a reset. Include unexpected
    // vehicles so stale rows fail recovery instead of disappearing.
    let mut query = db.prepare_cached(
        "SELECT vehicle_id,part,item_id,
         CASE WHEN length(record) BETWEEN 8 AND 4096 THEN record END
         FROM vehicle_cargo WHERE reset_id=?1 ORDER BY id LIMIT 193",
    )?;
    let mut rows = query.query([reset])?;
    while let Some(row) = rows.next()? {
        ensure!(row.get::<_, i16>(0)? == vehicle.0, "orphaned vehicle cargo");
        let part: u8 = row.get(1)?;
        let slot = part
            .checked_sub(1)
            .and_then(|n| result.get_mut(usize::from(n)))
            .context("invalid vehicle cargo part")?;
        ensure!(slot.len() < 32, "excessive vehicle cargo roots");
        let record = row.get_ref(3)?.as_blob()?;
        remaining = remaining
            .checked_sub(8 + record.len())
            .context("vehicle cargo exceeds full update")?;
        let item = Clothing::from_record(record, definitions)?;
        ensure!(
            item.id().0 == row.get::<_, i32>(2)?,
            "vehicle cargo identity mismatch"
        );
        check_item(&item, &parts)?;
        ensure!(
            item.ids().all(|id| ids.insert(id)),
            "duplicate vehicle cargo identity"
        );
        slot.push(item);
    }
    Ok(result)
}

/// Reserves all cargo IDs on `db` in `reset` with the active `definitions`.
///
/// Runs inside the startup transaction before loot or vehicle installation
/// can allocate new identities. A world without cargo needs no sedan table.
///
/// # Errors
///
/// The caller must roll back on invalid contents, duplicate IDs or a failed read.
pub(super) fn restore(
    db: &Connection,
    reset: i32,
    definitions: &Definitions,
) -> anyhow::Result<()> {
    let vehicle = db
        .query_row(
            "SELECT vehicle_id FROM vehicle_cargo WHERE reset_id=?1 LIMIT 1",
            [reset],
            |row| row.get::<_, i16>(0),
        )
        .optional()?;
    if let Some(id) = vehicle {
        let cargo = cargo_items(db, reset, VehicleId(id), definitions)?;
        for item in cargo.iter().flatten().flat_map(Clothing::ids) {
            reserve(db, reset, item)?;
        }
    }
    Ok(())
}

/// Reconstructs one root transfer and commits it with the character snapshot.
impl Cargo<'_> {
    /// Verifies that `moved` is the only change from `previous` to `next`.
    ///
    /// # Errors
    ///
    /// Rejects a wrong part, substituted record, duplicate ownership, invalid
    /// equipment or any additional mutation of the character.
    pub(super) fn validate(
        self,
        previous: &[u8],
        next: &[u8],
        moved: &Clothing,
    ) -> anyhow::Result<()> {
        ensure!((1..=6).contains(&self.part), "invalid vehicle cargo part");
        let mut inventory = Inventory::from_character(previous, self.definitions)?;
        if self.deposit {
            ensure!(
                inventory.take(moved.id())?.record() == moved.record(),
                "cargo record changed"
            );
        } else {
            inventory.insert(Clothing::from_record(moved.record(), self.definitions)?)?;
        }
        ensure!(
            inventory.to_character()? == next,
            "inconsistent vehicle cargo inventory"
        );
        Ok(())
    }

    /// Applies `moved` to the installed vehicle in `reset` on transaction `db`.
    ///
    /// # Errors
    ///
    /// The caller must roll back on a stale part or item, unallocated identity,
    /// conflicting ownership, excessive cargo or any storage failure.
    pub(super) fn apply(self, db: &Connection, reset: i32, moved: &Clothing) -> anyhow::Result<()> {
        check_item(moved, &installed(db, reset, self.vehicle)?)?;
        let mut allocated =
            db.prepare_cached("SELECT 1 FROM temp.inventory_ids WHERE reset_id=?1 AND item_id=?2")?;
        for id in moved.ids() {
            ensure!(
                allocated.exists([reset, id.0])?,
                "unreserved vehicle cargo identity"
            );
        }
        let changed = if self.deposit {
            db.prepare_cached(
                "INSERT INTO vehicle_cargo(reset_id,vehicle_id,part,item_id,record)
                 SELECT ?1,?2,?3,?4,?5 WHERE
                 (SELECT count(*) FROM vehicle_cargo WHERE reset_id=?1 AND vehicle_id=?2 AND part=?3)<32
                 AND (SELECT coalesce(sum(8+length(record)),0) FROM vehicle_cargo
                      WHERE reset_id=?1 AND vehicle_id=?2)+8+length(?5)<=?6"
            )?.execute(params![reset, self.vehicle.0, self.part, moved.id().0, moved.record(), i64::try_from(MAX_CARGO_BYTES)?])?
        } else {
            db.prepare_cached(
                "DELETE FROM vehicle_cargo WHERE reset_id=?1 AND vehicle_id=?2
                 AND part=?3 AND item_id=?4 AND record=?5",
            )?
            .execute(params![
                reset,
                self.vehicle.0,
                self.part,
                moved.id().0,
                moved.record()
            ])?
        };
        ensure!(changed == 1, "vehicle cargo transfer conflict");
        Ok(())
    }
}

/// Moves one `moved` root between `player` and `target` in `reset_id` on `db`.
///
/// Checks the complete edit from `previous` to `next`. Character and cargo
/// commit together while preserving the newest movement checkpoint.
///
/// # Errors
///
/// Rejects invalid edits, stale state, lost ownership or a failed transaction
/// without committing either owner's changes.
pub(crate) fn replace_cargo(
    db: &mut Connection,
    player: PlayerId,
    reset_id: i32,
    previous: &[u8],
    next: &[u8],
    target: Cargo<'_>,
    moved: &Clothing,
) -> anyhow::Result<()> {
    replace(
        db,
        player,
        reset_id,
        previous,
        next,
        Some(Transfer::Cargo { target, moved }),
    )
}
