//! Inventory snapshots and world drops committed together on the SQLite worker.

use super::{PlayerId, load_character};
use anyhow::{Context, ensure};
use protocol::{
    character::{Clothing, Definitions, Inventory},
    equipment::{Item, ItemId},
    login::Error,
    objects::{Square, floor_item, reindex_floor},
};
use rusqlite::{Connection, TransactionBehavior, params};
use std::collections::{HashMap, HashSet};

mod cargo;
/// Installed vehicle storage and atomic character exchanges.
pub(crate) use cargo::{Cargo, cargo_items, replace_cargo};
mod cartons;
mod craft;
/// Conditional movement of mapped empty cartons and restart validation.
pub(crate) use cartons::{replace_carton, restore_cartons};
/// Verified in-hand recipes and their atomic inventory replacements.
pub(crate) use craft::{Recipe, replace_craft};
mod stationary;
/// Operator-defined containers and atomic direct transfers.
pub(crate) use stationary::{
    Stationary, discover, register_station, replace_stationary, stationary_containers,
};

/// Maximum number of persistent loose objects per tile and floor.
pub(crate) const MAX_SQUARE_DROPS: usize = 16;

/// Maximum number of persistent loose objects for one world reset ID.
pub(crate) const MAX_WORLD_DROPS: usize = 4096;

/// One inventory instance transferred to the world by a committed drop.
pub(crate) struct FloorDrop {
    /// Positive character inventory ID, unique among drops in this world.
    pub(crate) item: ItemId,
    /// Destination tile and floor.
    pub(crate) square: Square,
    /// Complete unframed version-253 item from the server's inventory.
    pub(crate) record: Vec<u8>,
    /// Canonical AddItemToMap envelope for this item and square.
    pub(crate) body: Vec<u8>,
}

/// Creates and checks floor and stationary storage on `db` before admission.
///
/// # Errors
///
/// Propagates schema errors without replacing any existing world entries.
pub(super) fn initialize(db: &Connection) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS floor_drops (
            id INTEGER PRIMARY KEY,
            reset_id INTEGER NOT NULL,
            item_id INTEGER NOT NULL CHECK(item_id BETWEEN 1 AND 2147483647),
            x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
            y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
            z INTEGER NOT NULL CHECK(z BETWEEN -32 AND 31),
            record BLOB NOT NULL CHECK(length(record) BETWEEN 8 AND 4096),
            body BLOB NOT NULL CHECK(length(body)=length(record)+56),
            UNIQUE(reset_id, item_id)
        ) STRICT;
        CREATE INDEX IF NOT EXISTS floor_by_square ON floor_drops(reset_id,x,y,z);
        CREATE TEMP TABLE IF NOT EXISTS inventory_ids (
            reset_id INTEGER NOT NULL,
            item_id INTEGER NOT NULL CHECK(item_id BETWEEN 1 AND 2147483647),
            PRIMARY KEY(reset_id,item_id)
        ) STRICT, WITHOUT ROWID;",
    )?;
    db.prepare("SELECT id,reset_id,item_id,x,y,z,record,body FROM floor_drops LIMIT 0")?;
    cargo::initialize(db)?;
    stationary::initialize(db)?;
    cartons::initialize(db)
}

/// Reserves an existing or newly minted `item` once for world `reset_id` on `db`.
///
/// The connection-local index follows the single SQLite worker. A transfer
/// never changes the set of allocated IDs, even when the owner changes.
///
/// # Errors
///
/// Rejects duplicates, invalid IDs and SQLite failures in the caller's transaction.
pub(crate) fn reserve(db: &Connection, reset_id: i32, item: ItemId) -> anyhow::Result<()> {
    let inserted = db
        .prepare_cached(
            "INSERT INTO temp.inventory_ids(reset_id,item_id) VALUES(?1,?2)
             ON CONFLICT(reset_id,item_id) DO NOTHING",
        )?
        .execute(params![reset_id, item.0])?;
    ensure!(
        inserted == 1,
        "duplicate inventory instance {} in world {reset_id}",
        item.0
    );
    Ok(())
}

/// Rebuilds the worker's instance index before admitting players to `reset_id`.
///
/// Reads one character at a time from `db` and checks every instance, including
/// nested items, against `definitions`. Returns each placement and its parsed item in
/// insertion order, or an empty list for a world without floor items. Reserves
/// stationary contents before generating explicitly configured one-time loot.
/// Repairs conflicting legacy worn references in the same transaction.
///
/// # Errors
///
/// Rejects corrupt saves, duplicate identities across any locations, inconsistent
/// placement order and storage failures. Leaves persistent records unchanged.
pub(crate) fn restore_inventory(
    db: &Connection,
    reset_id: i32,
    definitions: &Definitions,
) -> anyhow::Result<Vec<(FloorDrop, Clothing)>> {
    let started = std::time::Instant::now();
    let layout = restore_cartons(db, reset_id)?;
    let mut carried = 0usize;
    let mut characters = 0usize;
    let mut items = 0usize;
    let mut repairs = Vec::new();
    let tx = db.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM temp.inventory_ids WHERE reset_id=?1",
        [reset_id],
    )?;
    {
        let mut query = tx.prepare(
            "SELECT player_id, CASE WHEN slot=0 AND version=253
             AND length(character) BETWEEN 1 AND 32768 THEN character END
             FROM characters WHERE reset_id=?1",
        )?;
        let mut rows = query.query([reset_id])?;
        while let Some(row) = rows.next()? {
            let owner: i64 = row.get(0)?;
            let (inventory, displaced) =
                Inventory::restore_character(row.get_ref(1)?.as_blob()?, definitions)
                    .with_context(|| format!("invalid inventory for player {owner}"))?;
            if displaced != 0 {
                repairs.push(PlayerId(owner));
            }
            for item in inventory.items() {
                if let Some(sprite) = item.carton_sprite() {
                    let state = layout
                        .held(world::furniture::Package {
                            owner: PlayerId(owner),
                            item: item.id().0,
                        })
                        .context("orphaned carried carton")?;
                    ensure!(
                        world::furniture::sprite(state.origin) == Some(sprite),
                        "wrong carried carton sprite"
                    );
                    carried += 1;
                }
            }
            characters += 1;
            for item in inventory.ids() {
                reserve(&tx, reset_id, item)
                    .with_context(|| format!("cannot reserve inventory for player {owner}"))?;
                items += 1;
            }
        }
    }
    ensure!(carried == layout.carried_count(), "missing carried carton");
    // Finish the SQLite scan before updating its source table. Keep only
    // affected IDs in memory, never a backlog of serialized characters.
    for &owner in &repairs {
        let stored = load_character(&tx, owner, reset_id)?.context("missing outfit owner")?;
        let (inventory, displaced) = Inventory::restore_character(&stored.bytes, definitions)?;
        let changed = tx.execute(
            "UPDATE characters SET character=?1 WHERE player_id=?2 AND reset_id=?3
             AND slot=0 AND version=253 AND character=?4",
            params![inventory.to_character()?, owner.0, reset_id, stored.bytes],
        )?;
        ensure!(
            changed == 1,
            "outfit repair conflict for player {}",
            owner.0
        );
        tracing::debug!(
            player_id = owner.0,
            reset_id,
            displaced,
            "staged legacy outfit repair"
        );
    }
    let mut placed = Vec::new();
    let mut floor_items = 0usize;
    let mut indices = HashMap::new();
    for drop in floor_drops(&tx, reset_id)? {
        let clothing = Clothing::from_record(&drop.record, definitions)?;
        ensure!(clothing.id() == drop.item, "saved floor identity mismatch");
        ensure!(
            clothing.carton_sprite().is_none(),
            "unsupported loose carton"
        );
        let square = drop.square;
        let index = indices.entry((square.x, square.y, square.z)).or_insert(0);
        ensure!(
            drop.index()? == *index,
            "inconsistent floor insertion order"
        );
        *index += 1;
        for item in clothing.ids() {
            reserve(&tx, reset_id, item)?;
            floor_items += 1;
        }
        placed.push((drop, clothing));
    }
    cargo::restore(&tx, reset_id, definitions)?;
    let (stationary_containers, stationary_items, seeded) =
        stationary::restore(&tx, reset_id, definitions)?;
    tx.commit()?;
    tracing::info!(
        reset_id,
        characters,
        repaired_outfits = repairs.len(),
        inventory_items = items,
        floor_items,
        floor_placements = placed.len(),
        moved_cartons = layout.changes().count(),
        map_slots = world::storage::count(),
        loot_version = world::loot::VERSION,
        stationary_containers,
        stationary_items,
        seeded,
        elapsed_ms = started.elapsed().as_millis(),
        "world inventories verified"
    );
    Ok(placed)
}

/// Returns exactly `N` bytes of `body` starting at `offset`.
///
/// # Errors
///
/// Rejects a missing or incomplete field in a stored envelope.
fn field<const N: usize>(body: &[u8], offset: usize) -> anyhow::Result<[u8; N]> {
    body.get(offset..)
        .and_then(|tail| tail.first_chunk())
        .copied()
        .context("incomplete floor item field")
}

/// Validates the cached envelope against the canonical item and location.
impl FloorDrop {
    /// Rebuilds the cached placement for a server-owned `bag` with edited contents.
    ///
    /// The square, object index, tile offsets and original drop time are preserved.
    /// The caller validates the bag tree and its ownership before staging the edit.
    ///
    /// # Errors
    ///
    /// Rejects a damaged cache, a non-container, a different instance or dictionary
    /// key and any replacement that cannot be encoded as a floor item.
    pub(crate) fn with_contents(&self, bag: &Clothing) -> Result<Self, Error> {
        if !bag.is_bag() || bag.id() != self.item || self.record.get(..2) != bag.record().get(..2) {
            return Err(Error::Field);
        }
        self.with_item(bag)
    }

    /// Builds a replacement for a validated floor `clock` at this same placement.
    ///
    /// # Errors
    ///
    /// Rejects different instance or dictionary IDs, unsupported state,
    /// changed item headers and damaged or unrepresentable placements.
    pub(crate) fn with_alarm(&self, clock: &Clothing) -> Result<Self, Error> {
        if clock.alarm().is_none()
            || self.item != clock.id()
            || self.record.len() != clock.record().len()
            || self.record.get(..16) != clock.record().get(..16)
        {
            return Err(Error::Field);
        }
        self.with_item(clock)
    }

    /// Returns this floor insertion's offsets in tiles.
    ///
    /// # Errors
    ///
    /// Rejects invalid placement framing, offsets or instance identity.
    pub(crate) fn offsets(&self) -> Result<[f32; 3], Error> {
        self.validate()
            .map(|(_, offsets, _)| offsets)
            .map_err(|_| Error::Field)
    }

    /// Rebuilds the same insertion with `offsets` in tiles and the rotated `item`.
    ///
    /// # Errors
    ///
    /// Rejects unknown orientation, changed identity or damaged placement data.
    pub(crate) fn repositioned(&self, item: &Clothing, offsets: [f32; 3]) -> Result<Self, Error> {
        if item.rotation().is_none()
            || self.item != item.id()
            || self.record.get(..7) != item.record().get(..7)
        {
            return Err(Error::Field);
        }
        let (index, _, age) = self.validate().map_err(|_| Error::Field)?;
        Ok(Self {
            square: self.square,
            item: self.item,
            body: floor_item(item.item(), self.square, index, offsets, age)?,
            record: item.record().to_vec(),
        })
    }

    /// Commits validated `offsets` and `item` together for `reset_id` on `db`.
    ///
    /// # Errors
    ///
    /// Returns a conflict for a stale source or propagates a placement or SQLite error.
    pub(crate) fn save_placement(
        &self,
        db: &Connection,
        reset_id: i32,
        item: &Clothing,
        offsets: [f32; 3],
    ) -> anyhow::Result<()> {
        self.update_record(db, reset_id, &self.repositioned(item, offsets)?)
    }

    /// Rebuilds the canonical floor insertion for the same validated `item`.
    ///
    /// # Errors
    ///
    /// Rejects damaged caches and unrepresentable replacements.
    fn with_item(&self, item: &Clothing) -> Result<Self, Error> {
        let (index, offset, age) = self.validate().map_err(|_| Error::Field)?;
        Ok(Self {
            square: self.square,
            item: self.item,
            body: floor_item(item.item(), self.square, index, offset, age)?,
            record: item.record().to_vec(),
        })
    }

    /// Commits a previously validated floor `clock` on `db` for `reset_id`.
    ///
    /// A single conditional update changes the record and replay atomically.
    /// No character or placement index participates in the change.
    ///
    /// # Errors
    ///
    /// Rejects identity changes, conflicting placements and SQLite failures.
    pub(crate) fn save_alarm(
        &self,
        db: &Connection,
        reset_id: i32,
        clock: &Clothing,
    ) -> anyhow::Result<()> {
        self.update_record(db, reset_id, &self.with_alarm(clock)?)
    }

    /// Returns the saved insertion index in the square's object list.
    ///
    /// # Errors
    ///
    /// Rejects an incomplete cached placement.
    fn index(&self) -> anyhow::Result<i32> {
        Ok(i32::from_be_bytes(field(
            &self.body,
            50 + self.record.len(),
        )?))
    }

    /// Rebuilds the message with the protocol encoder before storage or publication.
    ///
    /// Returns the object index, XYZ offsets in tiles and drop time in world hours.
    /// The caller separately validates definitions against the world's dictionary.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent identities, sizes, coordinates and placement data.
    fn validate(&self) -> anyhow::Result<(i32, [f32; 3], f64)> {
        let n = self.record.len();
        ensure!(
            (8..=4096).contains(&n) && self.body.len() == n + 56,
            "invalid floor record length"
        );
        let [hi, lo, 0xff, a, b, c, d, fields @ ..] = self.record.as_slice() else {
            anyhow::bail!("invalid floor record header")
        };
        ensure!(
            self.item.0 > 0 && self.item.0 == i32::from_be_bytes([*a, *b, *c, *d]),
            "inconsistent floor instance"
        );
        let item = Item {
            id: self.item,
            registry: i16::from_be_bytes([*hi, *lo]),
            fields,
        };
        let offset = [
            f32::from_be_bytes(field(&self.body, 5)?),
            f32::from_be_bytes(field(&self.body, 9)?),
            f32::from_be_bytes(field(&self.body, 13)?),
        ];
        let age = f64::from_be_bytes(field(&self.body, 29 + n)?);
        let index = self.index()?;
        ensure!(
            floor_item(item, self.square, index, offset, age)? == self.body,
            "inconsistent floor envelope"
        );
        Ok((index, offset, age))
    }

    /// Replaces only the contents of this placement in world `reset_id` on `db`.
    ///
    /// The caller checks `replacement` against this placement before opening
    /// the transaction. Updating the original row keeps square order stable.
    ///
    /// # Errors
    ///
    /// A stale or missing placement or failed write requires the caller to roll
    /// back the transaction, including the character update.
    fn update_record(
        &self,
        db: &Connection,
        reset_id: i32,
        replacement: &Self,
    ) -> anyhow::Result<()> {
        let Square { x, y, z } = self.square;
        let changed = db
            .prepare_cached(
                "UPDATE floor_drops SET record=?1,body=?2
                 WHERE reset_id=?3 AND item_id=?4 AND x=?5 AND y=?6 AND z=?7
                   AND record=?8 AND body=?9",
            )?
            .execute(params![
                replacement.record,
                replacement.body,
                reset_id,
                self.item.0,
                x,
                y,
                z,
                self.record,
                self.body
            ])?;
        ensure!(changed == 1, "floor item no longer matches");
        Ok(())
    }

    /// Inserts this drop in the caller's transaction on `db` for `reset_id`.
    ///
    /// # Errors
    ///
    /// Rejects exhausted world or square capacity, duplicate IDs and SQLite failures.
    fn insert(&self, db: &Connection, reset_id: i32) -> anyhow::Result<()> {
        let changed = db
            .prepare_cached(
                "INSERT INTO floor_drops(reset_id,item_id,x,y,z,record,body)
             SELECT ?1,?2,?3,?4,?5,?6,?7
             WHERE NOT EXISTS (SELECT 1 FROM cartons WHERE reset_id=?1 AND x=?3 AND y=?4 AND z=?5)
               AND (SELECT count(*) FROM floor_drops WHERE reset_id=?1) < ?8
               AND (SELECT count(*) FROM floor_drops
                    WHERE reset_id=?1 AND x=?3 AND y=?4 AND z=?5) < ?9
               AND NOT EXISTS (SELECT 1 FROM stationary_containers
                    WHERE reset_id=?1 AND x=?3 AND y=?4 AND z=?5)",
            )?
            .execute(params![
                reset_id,
                self.item.0,
                self.square.x,
                self.square.y,
                self.square.z,
                self.record,
                self.body,
                i64::try_from(MAX_WORLD_DROPS)?,
                i64::try_from(MAX_SQUARE_DROPS)?
            ])?;
        ensure!(
            changed == 1,
            "floor storage full or reserved for a stationary object"
        );
        Ok(())
    }

    /// Claims this exact placement in the caller's transaction on `db` for `reset_id`.
    ///
    /// The remaining world items keep their order. Only later entries on the
    /// same square need a new cached insertion index.
    ///
    /// # Errors
    ///
    /// Returns an error on a stale placement, inconsistent order, oversized
    /// square or failed write. The caller must roll back on error.
    fn claim(&self, db: &Connection, reset_id: i32) -> anyhow::Result<()> {
        let Square { x, y, z } = self.square;
        let removed: i64 = db
            .prepare_cached(
                "DELETE FROM floor_drops WHERE reset_id=?1 AND item_id=?2
                 AND x=?3 AND y=?4 AND z=?5 AND record=?6 AND body=?7 RETURNING id",
            )?
            .query_row(
                params![reset_id, self.item.0, x, y, z, self.record, self.body],
                |row| row.get(0),
            )
            .context("floor placement no longer matches")?;
        let index = self.index()?;
        let mut updates = Vec::new();
        {
            let mut query = db.prepare_cached(
                "SELECT id,item_id,
                    CASE WHEN length(record) BETWEEN 8 AND 4096 THEN record END,
                    CASE WHEN length(body) BETWEEN 64 AND 4152 THEN body END
                 FROM floor_drops WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4
                 ORDER BY id LIMIT ?5",
            )?;
            let mut rows =
                query.query(params![reset_id, x, y, z, i64::try_from(MAX_SQUARE_DROPS)?])?;
            let mut count = 0;
            while let Some(row) = rows.next()? {
                let id: i64 = row.get(0)?;
                ensure!(
                    count + 1 < i32::try_from(MAX_SQUARE_DROPS)?,
                    "square drop limit exceeded"
                );
                ensure!(
                    (id < removed) == (count < index),
                    "stale floor insertion index"
                );
                if id > removed {
                    let mut later = FloorDrop {
                        item: ItemId(row.get(1)?),
                        square: self.square,
                        record: row.get(2)?,
                        body: row.get(3)?,
                    };
                    later.validate()?;
                    ensure!(
                        later.index()? == count + 1,
                        "inconsistent floor insertion order"
                    );
                    reindex_floor(&mut later.body, count)?;
                    updates.push((id, later.body));
                }
                count += 1;
            }
            ensure!(index <= count, "missing earlier floor placement");
        }
        for (id, body) in updates {
            let changed = db
                .prepare_cached("UPDATE floor_drops SET body=?1 WHERE id=?2 AND reset_id=?3")?
                .execute(params![body, id, reset_id])?;
            ensure!(changed == 1, "floor reindex conflict");
        }
        Ok(())
    }
}

/// Loads the floor objects in `db` for `reset_id` in original insertion order.
///
/// Returns an empty list for a new world. SQLite bounds both blobs before
/// the worker copies them. The caller checks world-specific definitions.
///
/// # Errors
///
/// Rejects malformed or duplicate entries, excessive counts and SQLite errors.
/// Partial results are never returned.
pub(crate) fn floor_drops(db: &Connection, reset_id: i32) -> anyhow::Result<Vec<FloorDrop>> {
    let mut statement = db.prepare(
        "SELECT item_id,x,y,z,
           CASE WHEN length(record) BETWEEN 8 AND 4096 THEN record END,
           CASE WHEN length(body) BETWEEN 64 AND 4152 THEN body END
         FROM floor_drops WHERE reset_id=?1 ORDER BY id LIMIT ?2",
    )?;
    let mut rows = statement.query(params![reset_id, i64::try_from(MAX_WORLD_DROPS + 1)?])?;
    let mut drops = Vec::new();
    let mut ids = HashSet::new();
    let mut counts = HashMap::new();
    while let Some(row) = rows.next()? {
        ensure!(drops.len() < MAX_WORLD_DROPS, "world drop limit exceeded");
        let item = ItemId(row.get(0)?);
        ensure!(ids.insert(item), "duplicate floor instance");
        let square = Square {
            x: row.get(1)?,
            y: row.get(2)?,
            z: row.get(3)?,
        };
        let count = counts
            .entry((square.x, square.y, square.z))
            .or_insert(0usize);
        ensure!(*count < MAX_SQUARE_DROPS, "square drop limit exceeded");
        *count += 1;
        let entry = FloorDrop {
            item,
            square,
            record: row.get(4)?,
            body: row.get(5)?,
        };
        entry.validate()?;
        drops.push(entry);
    }
    Ok(drops)
}

/// Replaces the primary inventory for `player` in world `reset_id` on `db`.
///
/// Both `previous` and `next` are complete server-generated saves. Only
/// position bytes may differ between `previous` and the current row.
/// The latest stored coordinates override those in `next`. When `drop`
/// is present its item must leave the inventory in this same transaction.
///
/// # Errors
///
/// Rejects stale snapshots, unsupported headers, invalid sizes or drops,
/// missing characters and failed writes. Neither change commits on error.
pub(crate) fn save_inventory(
    db: &mut Connection,
    player: PlayerId,
    reset_id: i32,
    previous: &[u8],
    next: &[u8],
    drop: Option<&FloorDrop>,
) -> anyhow::Result<()> {
    replace(
        db,
        player,
        reset_id,
        previous,
        next,
        drop.map(Transfer::Drop),
    )
}

/// Moves `source` into `player`'s inventory in world `reset_id` on `db`.
///
/// The server-generated `next` save adds one unworn item to `previous`.
/// The latest movement checkpoint survives the transaction.
///
/// # Errors
///
/// Rejects stale snapshots, an absent or altered placement, incompatible
/// saves and failed writes. All inventory and floor changes roll back together.
pub(crate) fn pickup_inventory(
    db: &mut Connection,
    player: PlayerId,
    reset_id: i32,
    previous: &[u8],
    next: &[u8],
    source: &FloorDrop,
) -> anyhow::Result<()> {
    replace(
        db,
        player,
        reset_id,
        previous,
        next,
        Some(Transfer::Pickup(source)),
    )
}

/// Commits one direct transfer between a floor bag and `player` on `db`.
///
/// In world `reset_id`, `placements` contains the exact old and new caches
/// of the same bag. The tick owner validates both trees and the location of
/// `moved`. The worker verifies its serialized group in the two placements
/// and in the character snapshots `previous` and `next`. The most recent
/// movement checkpoint survives even if it arrived after staging.
///
/// # Errors
///
/// Rejects a changed placement, incompatible saves, mismatched transfers,
/// stale snapshots or a failed write without committing either update.
pub(crate) fn replace_floor_bag(
    db: &mut Connection,
    player: PlayerId,
    reset_id: i32,
    previous: &[u8],
    next: &[u8],
    placements: (&FloorDrop, &FloorDrop),
    moved: &Clothing,
) -> anyhow::Result<()> {
    let (source, replacement) = placements;
    replace(
        db,
        player,
        reset_id,
        previous,
        next,
        Some(Transfer::Bag {
            source,
            replacement,
            moved,
        }),
    )
}

/// Borrowed placements and transfer evidence for one inventory transaction.
#[derive(Clone, Copy)]
enum Transfer<'a> {
    /// One complete item tree exchanged with a vehicle part.
    Cargo {
        /// Installed vehicle, part, direction and verified item dictionary.
        target: Cargo<'a>,
        /// Exact version-253 root with all descendants.
        moved: &'a Clothing,
    },
    /// Root replacement already reconstructed and checked by [`replace_craft`].
    Craft {
        /// Consumed item whose reservation must exist.
        input: ItemId,
        /// Entire ordered yield to reserve in the same transaction.
        outputs: &'a [Clothing],
    },
    /// Move one empty carton and its exclusive inventory link.
    Carton {
        /// Same immutable item and character rules that admitted the owner.
        definitions: &'a Definitions,
        /// Expected original address, revision and location.
        before: world::furniture::State,
        /// Replacement with the same storage identity.
        after: world::furniture::State,
    },
    /// Exchange one complete root tree with a stationary map object.
    Stationary {
        /// Ordered contents before this transaction.
        source: &'a Stationary,
        /// Server-owned child, including any descendants.
        moved: &'a Clothing,
    },
    /// Two validated child changes against consecutive snapshots of one slot.
    StationPair {
        /// Source before each move and the exact transferred item in order.
        steps: [(&'a Stationary, &'a Clothing); 2],
    },
    /// A new floor placement taken from the player's inventory.
    Drop(
        /// Exact destination to insert.
        &'a FloorDrop,
    ),
    /// An existing floor placement transferred to the player.
    Pickup(
        /// Exact source to claim.
        &'a FloorDrop,
    ),
    /// Edit a container without removing it from its square.
    Bag {
        /// Exact placement to compare with the stored row.
        source: &'a FloorDrop,
        /// New contents in the same placement.
        replacement: &'a FloorDrop,
        /// Server-owned child, including any descendants.
        moved: &'a Clothing,
    },
}

/// Checks the serialized evidence for a transfer before any write.
impl Transfer<'_> {
    /// Verifies the one-item group exchanged between `previous`, `next` and the floor.
    ///
    /// Only the tick owner resolves definitions, membership and worn slots.
    /// Fixed-width hand references can change without altering the save size.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent floor metadata, substituted or duplicated groups
    /// and size changes incompatible with this transfer.
    fn validate(self, previous: &[u8], next: &[u8]) -> anyhow::Result<()> {
        let (with, without, group, extra) = match self {
            Self::Cargo { target, moved } => return target.validate(previous, next, moved),
            // These exchanges were checked against both complete inventories.
            Self::Craft { .. } | Self::StationPair { .. } => return Ok(()),
            Self::Carton {
                before,
                after,
                definitions,
            } => {
                return cartons::validate(previous, next, before, after, definitions);
            }
            Self::Stationary { source, moved } => {
                let group = single_group(moved.record())?;
                if source.deposit(moved)? {
                    (
                        previous,
                        next,
                        group,
                        match moved.garment().location.len() {
                            0 => 0,
                            n => n + 4,
                        },
                    )
                } else {
                    (next, previous, group, 0)
                }
            }
            Self::Drop(entry) | Self::Pickup(entry) => {
                entry.validate()?;
                let group = single_group(&entry.record)?;
                if matches!(self, Self::Drop(_)) {
                    (previous, next, group, 0)
                } else {
                    (next, previous, group, 0)
                }
            }
            Self::Bag {
                source,
                replacement,
                moved,
            } => {
                source.validate()?;
                replacement.validate()?;
                // Compare exact bytes outside the ID 129 length and record.
                // This preserves even the sign of a floating-point zero.
                ensure!(
                    source.item == replacement.item
                        && source.item != moved.id()
                        && source.square == replacement.square
                        && source.record.get(..7) == replacement.record.get(..7)
                        && source.body.get(..25) == replacement.body.get(..25)
                        && source.body.get(29 + source.record.len()..)
                            == replacement.body.get(29 + replacement.record.len()..),
                    "floor bag placement changed"
                );
                let group = single_group(moved.record())?;
                let deposit = source.record.len() < replacement.record.len();
                let (full, empty) = if deposit {
                    (replacement, source)
                } else {
                    (source, replacement)
                };
                ensure!(
                    full.record.len() == empty.record.len() + group.len()
                        && moves_one_group(&full.record, &empty.record, &group),
                    "transfer must change one floor bag group"
                );
                if deposit {
                    // A direct deposit can also remove a UTF location and a short slot.
                    (
                        previous,
                        next,
                        group,
                        match moved.garment().location.len() {
                            0 => 0,
                            n => n + 4,
                        },
                    )
                } else {
                    (next, previous, group, 0)
                }
            }
        };
        let expected = without.len() + group.len();
        ensure!(
            (with.len() == expected || with.len() == expected + extra)
                && moves_one_group(with, without, &group),
            "transfer must move exactly one inventory record"
        );
        Ok(())
    }
}

/// Frames an authoritative `record` as one complete version-253 inventory group.
///
/// # Errors
///
/// Rejects a record length outside the signed group size field.
fn single_group(record: &[u8]) -> anyhow::Result<Vec<u8>> {
    let size = i32::try_from(record.len())?;
    let mut group = Vec::with_capacity(8 + record.len());
    group.extend(1_i32.to_be_bytes());
    group.extend(size.to_be_bytes());
    group.extend_from_slice(record);
    Ok(group)
}

/// Returns whether `group` occurs once in `with` and never in `without`.
///
/// The caller constructs a nonempty length-prefixed group from a server record.
fn moves_one_group(with: &[u8], without: &[u8], group: &[u8]) -> bool {
    with.windows(group.len())
        .filter(|row| *row == group)
        .count()
        == 1
        && !without.windows(group.len()).any(|row| row == group)
}

/// Writes the inventory delta for `player` in `reset_id` on the caller's transaction `tx`.
///
/// Compares `previous` with storage excluding coordinates and preserves the latest
/// movement in `next`. The caller must roll back the transaction on error.
///
/// # Errors
///
/// Rejects a missing owner, a stale snapshot, malformed coordinates or a write conflict.
pub(super) fn write_inventory(
    tx: &Connection,
    player: PlayerId,
    reset_id: i32,
    previous: &[u8],
    next: &[u8],
) -> anyhow::Result<()> {
    let stored = load_character(tx, player, reset_id)?.context("missing inventory owner")?;
    ensure!(
        previous.len() == stored.bytes.len()
            && previous.get(..10) == stored.bytes.get(..10)
            && previous.get(22..) == stored.bytes.get(22..),
        "stale inventory snapshot"
    );
    let mut replacement = next.to_vec();
    replacement
        .get_mut(10..22)
        .context("missing inventory coordinates")?
        .copy_from_slice(
            stored
                .bytes
                .get(10..22)
                .context("missing saved coordinates")?,
        );
    let changed = tx.execute(
        "UPDATE characters SET character=?1 WHERE player_id=?2 AND reset_id=?3
         AND slot=0 AND version=253 AND character=?4 AND created_at=?5",
        params![
            replacement,
            player.0,
            reset_id,
            stored.bytes,
            stored.created_at
        ],
    )?;
    ensure!(changed == 1, "inventory update conflict");
    Ok(())
}

/// Replaces `previous` with `next` for `player` on `db` in world `reset_id`.
///
/// The optional `transfer` always commits with the character snapshot.
///
/// # Errors
///
/// Rejects incompatible, stale or inconsistent saves and transfers, missing
/// owners and failed writes without committing any change.
fn replace(
    db: &mut Connection,
    player: PlayerId,
    reset_id: i32,
    previous: &[u8],
    next: &[u8],
    transfer: Option<Transfer<'_>>,
) -> anyhow::Result<()> {
    for bytes in [previous, next] {
        ensure!(
            (28..=32768).contains(&bytes.len()) && bytes.starts_with(&[1, 1]),
            "incompatible inventory save"
        );
    }
    if let Some(change) = transfer {
        change.validate(previous, next)?;
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    write_inventory(&tx, player, reset_id, previous, next)?;
    match transfer {
        Some(Transfer::Cargo { target, moved }) => target.apply(&tx, reset_id, moved)?,
        Some(Transfer::Craft { input, outputs }) => craft::exchange(&tx, reset_id, input, outputs)?,
        Some(Transfer::Carton { before, after, .. }) => {
            cartons::apply(&tx, player, reset_id, before, after)?
        }
        Some(Transfer::Drop(entry)) => entry.insert(&tx, reset_id)?,
        Some(Transfer::Pickup(entry)) => entry.claim(&tx, reset_id)?,
        Some(Transfer::Stationary { source, moved }) => source.apply(&tx, reset_id, moved)?,
        Some(Transfer::StationPair { steps }) => {
            for (source, moved) in steps {
                source.apply(&tx, reset_id, moved)?;
            }
        }
        Some(Transfer::Bag {
            source,
            replacement,
            ..
        }) => source.update_record(&tx, reset_id, replacement)?,
        None => {}
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/profiles/inventory.rs"]
mod tests;
