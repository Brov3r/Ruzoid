//! Sparse locations and atomic ownership changes for single-compartment cartons.

use super::{Clothing, Definitions, Inventory, ItemId, PlayerId, Transfer, replace, reserve};
use anyhow::{Context, ensure};
use rusqlite::{Connection, params};
use std::sync::LazyLock;
use world::furniture::{Address, Layout, Location, Package, State, allowed, sprite};

/// Shared definitions for checking server-generated saves on the SQLite worker.
static DEFINITIONS: LazyLock<anyhow::Result<Definitions>> =
    LazyLock::new(|| crate::wardrobe::world_dictionary().map(|(_, definitions)| definitions));

/// Adds sparse carton locations to `db` after the stationary tables exist.
///
/// The immutable original address remains the only storage key. Odd revisions
/// are carried and even revisions are placed, including returns to the origin.
///
/// # Errors
///
/// Reports schema failures without replacing any inventory or placement.
pub(crate) fn initialize(db: &Connection) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS cartons (
            reset_id INTEGER NOT NULL,
            origin_x INTEGER NOT NULL CHECK(origin_x BETWEEN 0 AND 65535),
            origin_y INTEGER NOT NULL CHECK(origin_y BETWEEN 0 AND 65535),
            origin_z INTEGER NOT NULL CHECK(origin_z BETWEEN -32 AND 31),
            origin_object INTEGER NOT NULL CHECK(origin_object BETWEEN 1 AND 255),
            version INTEGER NOT NULL CHECK(version>0),
            x INTEGER CHECK(x BETWEEN 0 AND 65535),
            y INTEGER CHECK(y BETWEEN 0 AND 65535),
            z INTEGER CHECK(z BETWEEN -32 AND 31),
            object_index INTEGER CHECK(object_index BETWEEN 1 AND 255),
            owner_id INTEGER CHECK(owner_id>0),
            item_id INTEGER CHECK(item_id BETWEEN 1 AND 2147483647),
            PRIMARY KEY(reset_id,origin_x,origin_y,origin_z,origin_object),
            CHECK((version%2=1 AND x IS NULL AND y IS NULL AND z IS NULL
                   AND object_index IS NULL AND owner_id IS NOT NULL AND item_id IS NOT NULL)
               OR (version%2=0 AND x IS NOT NULL AND y IS NOT NULL AND z IS NOT NULL
                   AND object_index IS NOT NULL AND owner_id IS NULL AND item_id IS NULL))
        ) STRICT, WITHOUT ROWID;
        CREATE UNIQUE INDEX IF NOT EXISTS cartons_by_tile ON cartons(reset_id,x,y,z)
            WHERE x IS NOT NULL;
        CREATE UNIQUE INDEX IF NOT EXISTS cartons_by_item ON cartons(reset_id,item_id)
            WHERE item_id IS NOT NULL;
        CREATE TRIGGER IF NOT EXISTS no_carried_carton_deposit BEFORE INSERT ON stationary_items
        WHEN EXISTS (SELECT 1 FROM cartons WHERE reset_id=NEW.reset_id AND origin_x=NEW.x
            AND origin_y=NEW.y AND origin_z=NEW.z AND origin_object=NEW.object_index
            AND item_id IS NOT NULL)
        BEGIN SELECT RAISE(ABORT,'carton no longer placed'); END;
        CREATE TRIGGER IF NOT EXISTS no_station_over_carton BEFORE INSERT ON stationary_containers
        WHEN EXISTS (SELECT 1 FROM cartons WHERE reset_id=NEW.reset_id AND x=NEW.x
            AND y=NEW.y AND z=NEW.z)
          OR EXISTS (SELECT 1 FROM cartons WHERE reset_id=NEW.reset_id AND origin_x=NEW.x
            AND origin_y=NEW.y AND origin_z=NEW.z)
        BEGIN SELECT RAISE(ABORT,'tile occupied by carton'); END;",
    )?;
    Ok(())
}

/// Checks the original slot of `origin` and the optional current `address` on `db`.
///
/// In world `reset`, a restored placed box may contain items. Set `empty` for
/// carried boxes and for either side of every move.
///
/// # Errors
///
/// Rejects missing or extra slots, unexplored or conflicting storage, occupied
/// tiles, unexpected items and SQLite failures.
fn check_slot(
    db: &Connection,
    reset: i32,
    origin: Address,
    address: Option<Address>,
    empty: bool,
) -> anyhow::Result<()> {
    let [x, y, z] = origin.square;
    let valid: bool = db
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM stationary_containers
             WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5
               AND container_index=0 AND initialized=1)
           AND NOT EXISTS(SELECT 1 FROM stationary_containers
             WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4
               AND (object_index<>?5 OR container_index<>0))
           AND NOT EXISTS(SELECT 1 FROM floor_drops
             WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4)
           AND (NOT ?6 OR NOT EXISTS(SELECT 1 FROM stationary_items
             WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4))",
        )?
        .query_row(params![reset, x, y, z, origin.object, empty], |r| r.get(0))?;
    ensure!(valid, "carton slot unavailable at {origin:?}");
    if let Some(target) = address.filter(|&target| target != origin) {
        let [x, y, z] = target.square;
        let occupied: bool = db
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM floor_drops
                 WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4)
               OR EXISTS(SELECT 1 FROM stationary_containers
                 WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4)",
            )?
            .query_row([reset, x, y, z], |r| r.get(0))?;
        ensure!(
            allowed(target) && !occupied,
            "invalid carton tile {target:?}"
        );
    }
    Ok(())
}

/// Restores only changed furniture for world `reset` from `db`.
///
/// Returns an empty layout for an untouched world. The caller must also
/// match the carried instances against the character inventory scan.
///
/// # Errors
///
/// Rejects unknown origins, malformed revisions, conflicting locations,
/// inconsistent storage or SQLite errors without publishing a partial layout.
pub(crate) fn restore_cartons(db: &Connection, reset: i32) -> anyhow::Result<Layout> {
    let mut layout = Layout::default();
    let mut query = db.prepare(
        "SELECT origin_x,origin_y,origin_z,origin_object,version,x,y,z,object_index,owner_id,item_id
         FROM cartons WHERE reset_id=?1",
    )?;
    let mut rows = query.query([reset])?;
    while let Some(row) = rows.next()? {
        let origin = Address {
            square: [row.get(0)?, row.get(1)?, row.get(2)?],
            object: row.get(3)?,
        };
        let version = u64::try_from(row.get::<_, i64>(4)?)?;
        let location = if let Some(owner) = row.get::<_, Option<i64>>(9)? {
            check_slot(db, reset, origin, None, true)?;
            Location::Carried(Package {
                owner: PlayerId(owner),
                item: row.get(10)?,
            })
        } else {
            let address = Address {
                square: [row.get(5)?, row.get(6)?, row.get(7)?],
                object: row.get(8)?,
            };
            check_slot(db, reset, origin, Some(address), false)?;
            Location::Placed(address)
        };
        layout.restore(State {
            origin,
            version,
            location,
        })?;
    }
    Ok(layout)
}

/// Verifies that `previous` becomes `next` by the exact edit from `before` to `after`.
///
/// # Errors
///
/// Rejects mismatched revisions, unsupported sprites, substitutions, held
/// items and changes to other inventory or character fields.
pub(super) fn validate(
    previous: &[u8],
    next: &[u8],
    before: State,
    after: State,
) -> anyhow::Result<()> {
    ensure!(
        before.origin == after.origin && before.version.checked_add(1) == Some(after.version),
        "invalid carton revision"
    );
    let sprite = sprite(before.origin).context("unsupported carton origin")?;
    let definitions = DEFINITIONS
        .as_ref()
        .map_err(|error| anyhow::anyhow!("carton dictionary: {error}"))?;
    let mut inventory = Inventory::from_character(previous, definitions)?;
    match (before.location, after.location) {
        (Location::Placed(_), Location::Carried(package)) => {
            inventory.insert(Clothing::carton(ItemId(package.item), sprite, definitions)?)?;
        }
        (Location::Carried(package), Location::Placed(_)) => {
            let id = ItemId(package.item);
            ensure!(
                !inventory.held(id) && inventory.take(id)?.carton_sprite() == Some(sprite),
                "wrong carried carton"
            );
        }
        _ => anyhow::bail!("invalid carton location change"),
    }
    ensure!(
        inventory.to_character()? == next,
        "inconsistent carton inventory edit"
    );
    Ok(())
}

/// Changes location and reservation for `player` in world `reset` on `db`.
///
/// Runs after the character update in the same immediate transaction.
/// The old revision and complete location in `before` must still match.
/// A first pickup inserts the only row for this origin.
///
/// # Errors
///
/// The caller must roll back on stale state, substituted ownership,
/// occupied tiles, invalid reservations or any failed write of `after`.
pub(super) fn apply(
    db: &Connection,
    player: PlayerId,
    reset: i32,
    before: State,
    after: State,
) -> anyhow::Result<()> {
    let origin = before.origin;
    let [ox, oy, oz] = origin.square;
    let object = origin.object;
    let revision = i64::try_from(before.version)?;
    let next = i64::try_from(after.version)?;
    let changed = match (before.location, after.location) {
        (Location::Placed(source), Location::Carried(package)) if package.owner == player => {
            check_slot(db, reset, origin, Some(source), true)?;
            reserve(db, reset, ItemId(package.item))?;
            if before.version == 0 {
                ensure!(source == origin, "carton missing at original tile");
                db.prepare_cached(
                    "INSERT INTO cartons(reset_id,origin_x,origin_y,origin_z,origin_object,
                        version,owner_id,item_id) VALUES(?1,?2,?3,?4,?5,1,?6,?7)",
                )?
                .execute(params![
                    reset,
                    ox,
                    oy,
                    oz,
                    object,
                    player.0,
                    package.item
                ])?
            } else {
                let [x, y, z] = source.square;
                db.prepare_cached(
                    "UPDATE cartons SET version=?6,x=NULL,y=NULL,z=NULL,object_index=NULL,
                        owner_id=?7,item_id=?8
                     WHERE reset_id=?1 AND origin_x=?2 AND origin_y=?3 AND origin_z=?4
                       AND origin_object=?5 AND version=?9 AND x=?10 AND y=?11 AND z=?12
                       AND object_index=?13",
                )?
                .execute(params![
                    reset,
                    ox,
                    oy,
                    oz,
                    object,
                    next,
                    player.0,
                    package.item,
                    revision,
                    x,
                    y,
                    z,
                    source.object
                ])?
            }
        }
        (Location::Carried(package), Location::Placed(target)) if package.owner == player => {
            check_slot(db, reset, origin, Some(target), true)?;
            let released = db
                .prepare_cached("DELETE FROM temp.inventory_ids WHERE reset_id=?1 AND item_id=?2")?
                .execute([reset, package.item])?;
            ensure!(released == 1, "missing carton reservation");
            let [x, y, z] = target.square;
            db.prepare_cached(
                "UPDATE cartons SET version=?6,x=?7,y=?8,z=?9,object_index=?10,
                    owner_id=NULL,item_id=NULL
                 WHERE reset_id=?1 AND origin_x=?2 AND origin_y=?3 AND origin_z=?4
                   AND origin_object=?5 AND version=?11 AND owner_id=?12 AND item_id=?13",
            )?
            .execute(params![
                reset,
                ox,
                oy,
                oz,
                object,
                next,
                x,
                y,
                z,
                target.object,
                revision,
                player.0,
                package.item
            ])?
        }
        _ => anyhow::bail!("carton owner or operation mismatch"),
    };
    ensure!(changed == 1, "stale carton location");
    Ok(())
}

/// Commits a single empty carton move for `player` in world `reset` on `db`.
///
/// The server-generated saves `previous` and `next` correspond to the world
/// snapshots `before` and `after`. The current movement checkpoint survives.
///
/// # Errors
///
/// Conflicts, invalid moves and database failures leave both snapshots and
/// the instance reservation unchanged.
pub(crate) fn replace_carton(
    db: &mut Connection,
    player: PlayerId,
    reset: i32,
    previous: &[u8],
    next: &[u8],
    before: State,
    after: State,
) -> anyhow::Result<()> {
    replace(
        db,
        player,
        reset,
        previous,
        next,
        Some(Transfer::Carton { before, after }),
    )
}

#[cfg(test)]
#[path = "../../../tests/unit/profiles/inventory/cartons.rs"]
mod tests;
