//! Persistent contents of recognized map containers and explicit local slots.
//!
//! A cold map slot is initialized by the SQLite worker on first disclosure.
//! Only startup may initialize explicitly configured loot. Live transfers
//! compare the complete bounded row set before inserting or deleting one tree.

use super::{Clothing, Definitions, Inventory, ItemId, PlayerId, Transfer, replace, reserve};
use anyhow::{Context, ensure};
use protocol::equipment::Container;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::collections::HashSet;

/// Maximum number of configured containers loaded for one world reset.
const MAX_CONTAINERS: usize = 256;

/// Maximum instances per container, including descendants of bags.
const MAX_INSTANCES: u8 = 32;

/// Registers one operator-verified map slot on `db` for `reset_id`.
///
/// The local command supplies `fields` in X, Y, Z, object index, container
/// index and instance capacity order with an optional initial item type.
/// The next startup validates and populates the new slot. Repeating the
/// command cannot replace a registration or refill its inventory.
///
/// # Errors
///
/// Rejects invalid fields, unknown loot, reserved troughs, collisions with floor placements,
/// duplicate registrations, exhausted slot capacity and SQLite errors.
pub(crate) fn register_station(
    db: &Connection,
    reset_id: i32,
    fields: &[&str],
) -> anyhow::Result<()> {
    let [x, y, z, object, index, capacity, rest @ ..] = fields else {
        anyhow::bail!("expected X Y Z OBJECT INDEX CAPACITY [Base.Bag_Schoolbag]");
    };
    let initial = match rest {
        [] => None,
        ["Base.Bag_Schoolbag"] => Some("Base.Bag_Schoolbag"),
        _ => anyhow::bail!("expected at most one supported initial item (Base.Bag_Schoolbag)"),
    };
    let slot = Stationary {
        target: Container::Object {
            square: [x.parse()?, y.parse()?, z.parse()?],
            object: object.parse()?,
            index: index.parse()?,
        },
        capacity: capacity.parse()?,
        contents: Vec::new(),
    };
    let [reset, x, y, z, object, index] = slot.key(reset_id)?;
    ensure!(
        !slot.passive(),
        "a passive trough cannot be registered as stationary storage"
    );
    ensure!(
        world::storage::lookup([x, y, z], i16::try_from(object)?, i16::try_from(index)?).is_none(),
        "this map container is discovered automatically"
    );
    let tx = db.unchecked_transaction()?;
    let mut registered = tx.prepare(
        "SELECT x,y,z,object_index,container_index FROM stationary_containers WHERE reset_id=?1",
    )?;
    let mut addresses = registered.query([reset_id])?;
    let mut manual = 0;
    while let Some(row) = addresses.next()? {
        if world::storage::lookup(
            [row.get(0)?, row.get(1)?, row.get(2)?],
            row.get(3)?,
            row.get(4)?,
        )
        .is_none()
        {
            manual += 1;
            ensure!(
                manual < MAX_CONTAINERS,
                "stationary container limit reached"
            );
        }
    }
    drop(addresses);
    drop(registered);
    let inserted = tx.execute(
        "INSERT INTO stationary_containers(reset_id,x,y,z,object_index,container_index,capacity,initial_item)
         SELECT ?1,?2,?3,?4,?5,?6,?7,?8
         WHERE NOT EXISTS (SELECT 1 FROM floor_drops WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4)",
        params![reset,x,y,z,object,index,slot.capacity,initial],
    ).context("register a new stationary container without replacing existing contents")?;
    tx.commit()?;
    ensure!(
        inserted == 1,
        "stationary container limit reached or tile has floor placements"
    );
    tracing::info!(
        reset_id,
        x,
        y,
        z,
        object,
        index,
        capacity = slot.capacity,
        ?initial,
        "registered stationary container for next startup"
    );
    Ok(())
}

/// Reads at most one excess root in insertion order, bounding blobs before copying.
const CONTENTS: &str = "SELECT item_id, CASE WHEN length(record) BETWEEN 8 AND 4096
    THEN record END FROM stationary_items WHERE reset_id=?1 AND x=?2 AND y=?3
    AND z=?4 AND object_index=?5 AND container_index=?6 ORDER BY id LIMIT 33";

/// A stationary container and its authoritative contents in insertion order.
#[derive(Clone)]
pub(crate) struct Stationary {
    /// An existing map object and container slot selected by the operator.
    pub(crate) target: Container,
    /// Maximum number of instances including nested contents, from one to 32.
    pub(crate) capacity: u8,
    /// Direct children with complete immutable records for their descendants.
    pub(crate) contents: Vec<Clothing>,
}

/// Creates empty storage on `db` without registering any world objects.
///
/// # Errors
///
/// Propagates schema failures. Existing registrations and item rows are retained.
pub(super) fn initialize(db: &Connection) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS stationary_containers (
            reset_id INTEGER NOT NULL,
            x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
            y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
            z INTEGER NOT NULL CHECK(z BETWEEN -32 AND 31),
            object_index INTEGER NOT NULL CHECK(object_index BETWEEN 0 AND 32767),
            container_index INTEGER NOT NULL CHECK(container_index BETWEEN 0 AND 32767),
            capacity INTEGER NOT NULL CHECK(capacity BETWEEN 1 AND 32),
            initial_item TEXT DEFAULT NULL CHECK(initial_item IS NULL OR initial_item='Base.Bag_Schoolbag'),
            initialized INTEGER NOT NULL DEFAULT 0 CHECK(initialized IN (0,1)),
            PRIMARY KEY(reset_id,x,y,z,object_index,container_index)
        ) STRICT, WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS stationary_items (
            id INTEGER PRIMARY KEY,
            reset_id INTEGER NOT NULL,
            x INTEGER NOT NULL,
            y INTEGER NOT NULL,
            z INTEGER NOT NULL,
            object_index INTEGER NOT NULL,
            container_index INTEGER NOT NULL,
            item_id INTEGER NOT NULL CHECK(item_id BETWEEN 1 AND 2147483647),
            record BLOB NOT NULL CHECK(length(record) BETWEEN 8 AND 4096),
            UNIQUE(reset_id,item_id),
            FOREIGN KEY(reset_id,x,y,z,object_index,container_index)
              REFERENCES stationary_containers(reset_id,x,y,z,object_index,container_index)
        ) STRICT;
        CREATE INDEX IF NOT EXISTS stationary_by_target
            ON stationary_items(reset_id,x,y,z,object_index,container_index);",
    )?;
    Ok(())
}

/// Validates an operator-selected target and its bounded ownership changes.
impl Stationary {
    /// Checks the physical destination's restrictions on an incoming root `item`.
    ///
    /// In the validated Build 42.23.0 subset, a nonempty wearable slot on
    /// a non-bag identifies a Clothing instance. The complete base catalog
    /// has no item assigned the FitsClothingRack tag. Withdrawals of
    /// previously stored roots do not depend on these deposit restrictions.
    pub(crate) fn accepts(&self, item: &Clothing) -> bool {
        let Container::Object {
            square,
            object,
            index,
        } = self.target
        else {
            return false;
        };
        !self.passive()
            && ((!item.is_bag() && !item.garment().location.is_empty())
                || !world::storage::clothing_rack(square, object, index))
    }

    /// Identifies a passive trough at this exact object, regardless of slot.
    fn passive(&self) -> bool {
        matches!(self.target, Container::Object { square, object, .. }
            if world::storage::trough(square, object).is_some())
    }

    /// Returns the map policy for this exact endpoint, absent for local extensions.
    fn mapped(&self) -> Option<world::storage::Slot> {
        let Container::Object {
            square,
            object,
            index,
        } = self.target
        else {
            return None;
        };
        world::storage::lookup(square, object, index)
    }

    /// Loads the direct children from `db` for `reset_id` using server `definitions`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent, excessive or malformed records. Discard this
    /// unpublished snapshot if reading or validation fails.
    fn read_contents(
        &mut self,
        db: &Connection,
        reset_id: i32,
        definitions: &Definitions,
    ) -> anyhow::Result<()> {
        let mut items = db.prepare_cached(CONTENTS)?;
        let mut children = items.query(self.key(reset_id)?)?;
        while let Some(child) = children.next()? {
            ensure!(
                self.contents.len() < usize::from(self.capacity),
                "too many stationary roots"
            );
            let id = ItemId(child.get(0)?);
            let item = Clothing::from_record(child.get_ref(1)?.as_blob()?, definitions)
                .with_context(|| format!("invalid stationary record {}", id.0))?;
            ensure!(
                item.carton_sprite().is_none(),
                "invalid stored furniture package"
            );
            ensure!(item.id() == id, "stationary item identity mismatch");
            self.contents.push(item);
        }
        self.validate(None)
    }

    /// Returns the six database key fields for this container in `reset_id`.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable coordinates, non-object targets and invalid limits.
    fn key(&self, reset_id: i32) -> anyhow::Result<[i32; 6]> {
        let Container::Object {
            square: [x, y, z],
            object,
            index,
        } = self.target
        else {
            anyhow::bail!("stationary container requires a map object")
        };
        ensure!(
            (0..65536).contains(&x)
                && (0..65536).contains(&y)
                && (-32..=31).contains(&z)
                && object >= 0
                && index >= 0
                && (1..=MAX_INSTANCES).contains(&self.capacity),
            "invalid stationary container {:?}",
            self.target
        );
        Ok([reset_id, x, y, z, i32::from(object), i32::from(index)])
    }

    /// Checks the current contents and an optional incoming `extra` tree.
    ///
    /// # Errors
    ///
    /// Rejects duplicate identities and excess capacity including nested instances.
    fn validate(&self, extra: Option<&Clothing>) -> anyhow::Result<()> {
        let mut ids = HashSet::with_capacity(usize::from(self.capacity));
        for id in self.contents.iter().chain(extra).flat_map(Clothing::ids) {
            ensure!(
                ids.len() < usize::from(self.capacity) && ids.insert(id),
                "duplicate item or full stationary container {:?}",
                self.target
            );
        }
        Ok(())
    }

    /// Returns whether `moved` enters the container rather than leaving a direct slot.
    ///
    /// # Errors
    ///
    /// Rejects a substituted child, conflicting nested ownership or insufficient room.
    pub(super) fn deposit(&self, moved: &Clothing) -> anyhow::Result<bool> {
        let current = self.contents.iter().find(|item| item.id() == moved.id());
        if let Some(item) = current {
            ensure!(item.record() == moved.record(), "stationary child changed");
        } else {
            ensure!(
                self.accepts(moved),
                "item rejected by stationary destination"
            );
        }
        self.validate(current.is_none().then_some(moved))?;
        Ok(current.is_none())
    }

    /// Transfers two matching plain items between this slot and `player` in one SQLite commit.
    ///
    /// Rebuilds the character from `previous` and the ordered `pair`, compares
    /// it with `next` and validates the intermediate slot. Both row changes on
    /// `db` must observe the expected contents in the same `reset_id`.
    ///
    /// # Errors
    ///
    /// Rejects mixed or duplicate entries, equipment changes, capacity errors,
    /// substituted records, stale snapshots and failed writes without partial effects.
    pub(crate) fn replace_pair(
        &self,
        db: &mut Connection,
        player: PlayerId,
        reset_id: i32,
        previous: &Inventory,
        next: &Inventory,
        pair: [&Clothing; 2],
    ) -> anyhow::Result<()> {
        let [first, second] = pair;
        ensure!(
            first.plain_pair_weight_milli(second).is_some(),
            "incompatible simple item pair"
        );
        let mut candidate = previous.clone();
        let mut intermediate = self.clone();
        let deposit = self.deposit(first)?;
        for item in pair {
            let id = item.id();
            ensure!(
                !previous.held(id) && !previous.worn(id),
                "equipped item in pair"
            );
            if deposit {
                ensure!(
                    candidate.take(id)?.record() == item.record(),
                    "pair item changed"
                );
            } else {
                candidate.insert(item.clone())?;
            }
        }
        if deposit {
            intermediate.contents.push(first.clone());
        } else {
            intermediate
                .contents
                .retain(|child| child.id() != first.id());
        }
        ensure!(
            intermediate.deposit(second)? == deposit,
            "mixed pair direction"
        );
        let replacement = next.to_character()?;
        ensure!(
            candidate.to_character()? == replacement,
            "unexpected pair replacement"
        );
        replace(
            db,
            player,
            reset_id,
            &previous.to_character()?,
            &replacement,
            Some(Transfer::StationPair {
                steps: [(self, first), (&intermediate, second)],
            }),
        )
    }

    /// Claims a loose item from `floor` and deposits `moved` into this exact slot.
    ///
    /// The immediate transaction on `db` rechecks the entire source placement
    /// and ordered destination in `reset_id`. No character snapshot changes.
    ///
    /// # Errors
    ///
    /// Rejects a mismatched record, stale endpoint, full slot or database error.
    /// A failed insertion also rolls back the deletion and any shifted indices.
    pub(crate) fn accept_floor(
        &self,
        db: &mut Connection,
        reset_id: i32,
        floor: &super::FloorDrop,
        moved: &Clothing,
    ) -> anyhow::Result<()> {
        floor.validate()?;
        ensure!(
            floor.item == moved.id() && floor.record == moved.record() && self.deposit(moved)?,
            "stationary floor source mismatch"
        );
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        floor.claim(&tx, reset_id)?;
        self.apply(&tx, reset_id, moved)?;
        tx.commit()?;
        Ok(())
    }

    /// Moves a direct child `moved` into `destination` on `db` in `reset_id`.
    ///
    /// Both slots are compared in order by their original storage addresses.
    ///
    /// # Errors
    ///
    /// Rejects aliasing, invalid membership, full slots or stale records.
    /// SQLite failures roll back both changes.
    pub(crate) fn send_to(
        &self,
        db: &mut Connection,
        reset_id: i32,
        moved: &Clothing,
        destination: &Self,
    ) -> anyhow::Result<()> {
        ensure!(
            self.target != destination.target
                && !self.deposit(moved)?
                && destination.deposit(moved)?,
            "invalid stationary transfer"
        );
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.apply(&tx, reset_id, moved)?;
        destination.apply(&tx, reset_id, moved)?;
        tx.commit()?;
        Ok(())
    }

    /// Drops `moved` at the exact placement `row` on `db` in `reset_id`.
    ///
    /// # Errors
    ///
    /// Rejects stale slots, changed records and database errors without
    /// consuming the source instance.
    pub(crate) fn send_to_floor(
        &self,
        db: &mut Connection,
        reset_id: i32,
        moved: &Clothing,
        row: &super::FloorDrop,
    ) -> anyhow::Result<()> {
        let (index, _, _) = row.validate()?;
        ensure!(
            row.item == moved.id() && row.record == moved.record() && !self.deposit(moved)?,
            "invalid stationary drop"
        );
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let count: i32 = tx
            .prepare_cached(
                "SELECT count(*) FROM floor_drops WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4",
            )?
            .query_row(
                params![reset_id, row.square.x, row.square.y, row.square.z],
                |r| r.get(0),
            )?;
        ensure!(index == count, "stale stationary drop index");
        self.apply(&tx, reset_id, moved)?;
        row.insert(&tx, reset_id)?;
        tx.commit()?;
        Ok(())
    }

    /// Checks the original contents and moves `moved` on `db` in world `reset_id`.
    ///
    /// Runs inside the character transaction. The ordered comparison also detects
    /// concurrent changes to unrelated children or the configured capacity.
    ///
    /// # Errors
    ///
    /// Rejects a stale source, missing registration or failed write. The caller
    /// must roll back both sides on any error.
    pub(super) fn apply(
        &self,
        db: &Connection,
        reset_id: i32,
        moved: &Clothing,
    ) -> anyhow::Result<()> {
        ensure!(
            !self.passive(),
            "cannot transfer items through a passive trough"
        );
        let key = self.key(reset_id)?;
        let capacity: u8 = db
            .prepare_cached(
                "SELECT capacity FROM stationary_containers WHERE reset_id=?1 AND x=?2 AND y=?3
             AND z=?4 AND object_index=?5 AND container_index=?6 AND initialized=1",
            )?
            .query_row(key, |row| row.get(0))
            .context("missing initialized stationary container")?;
        ensure!(capacity == self.capacity, "stationary capacity changed");
        {
            let mut query = db.prepare_cached(CONTENTS)?;
            let mut rows = query.query(key)?;
            for expected in &self.contents {
                let row = rows.next()?.context("stationary child missing")?;
                ensure!(
                    row.get::<_, i32>(0)? == expected.id().0
                        && row.get_ref(1)?.as_blob()? == expected.record(),
                    "stale stationary contents"
                );
            }
            ensure!(rows.next()?.is_none(), "unexpected stationary child");
        }
        if self.contents.iter().any(|item| item.id() == moved.id()) {
            let changed = db
                .prepare_cached(
                    "DELETE FROM stationary_items WHERE reset_id=?1 AND item_id=?2 AND record=?3",
                )?
                .execute(params![reset_id, moved.id().0, moved.record()])?;
            ensure!(changed == 1, "stationary withdrawal conflict");
        } else {
            ensure!(
                self.accepts(moved),
                "item rejected by stationary destination"
            );
            insert(db, key, moved)?;
        }
        Ok(())
    }
}

/// Appends a server-owned `item` under the complete stationary `key` on `db`.
///
/// # Errors
///
/// Propagates failed writes or an identity collision to the owning transaction.
fn insert(db: &Connection, key: [i32; 6], item: &Clothing) -> anyhow::Result<()> {
    let [reset, x, y, z, object, index] = key;
    let changed = db.prepare_cached(
        "INSERT INTO stationary_items(reset_id,x,y,z,object_index,container_index,item_id,record)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
    )?.execute(params![reset, x, y, z, object, index, item.id().0, item.record()])?;
    ensure!(changed == 1, "stationary insertion conflict");
    Ok(())
}

/// Loads the containers for `reset_id` on `db` using server `definitions`.
///
/// Calls `visit` in target order with each validated container and a flag
/// indicating that its first startup should create a schoolbag. Returns the
/// number of visited containers. With `extensions_only`, skip previously
/// validated mapped rows and the global orphan check on the second pass.
/// No query copies an unbounded item blob.
///
/// # Errors
///
/// Rejects invalid targets, unsupported loot, malformed records, orphan rows
/// and capacity violations. Propagates visitor failures to the caller.
fn scan(
    db: &Connection,
    reset_id: i32,
    definitions: &Definitions,
    extensions_only: bool,
    mut visit: impl FnMut(Stationary, bool) -> anyhow::Result<()>,
) -> anyhow::Result<usize> {
    let mut query = db.prepare(
        "SELECT x,y,z,object_index,container_index,capacity,initialized,
            CASE WHEN initial_item IS NULL THEN 0 WHEN initial_item='Base.Bag_Schoolbag' THEN 1 END
         FROM stationary_containers WHERE reset_id=?1
         ORDER BY x,y,z,object_index,container_index LIMIT ?2",
    )?;
    let mut rows = query.query(params![
        reset_id,
        i64::try_from(MAX_CONTAINERS + world::storage::count() + 1)?
    ])?;
    let mut manual = 0;
    let mut count = 0;
    let mut roots = 0_i64;
    while let Some(row) = rows.next()? {
        let mut entry = Stationary {
            target: Container::Object {
                square: [row.get(0)?, row.get(1)?, row.get(2)?],
                object: row.get(3)?,
                index: row.get(4)?,
            },
            capacity: row.get(5)?,
            contents: Vec::new(),
        };
        let initialized: u8 = row.get(6)?;
        ensure!(initialized <= 1, "invalid stationary initialization flag");
        let requested: bool = row.get(7).context("unsupported stationary loot")?;
        let manual_slot = entry.mapped().is_none();
        let passive = manual_slot && entry.passive();
        if manual_slot {
            manual += 1;
            ensure!(manual <= MAX_CONTAINERS, "too many stationary containers");
        }
        if extensions_only && (!manual_slot || passive) {
            continue;
        }
        entry.read_contents(db, reset_id, definitions)?;
        roots += i64::try_from(entry.contents.len())?;
        if passive {
            tracing::warn!(reset_id, target=?entry.target, items=entry.contents.len(),
                "preserved registered trough contents without publishing a storage endpoint");
        }
        let seed = requested && initialized == 0 && !passive && entry.contents.is_empty();
        visit(entry, seed)?;
        count += 1;
    }
    if extensions_only {
        return Ok(count);
    }
    // Operators can edit the database with foreign keys disabled.
    let stored: i64 = db.query_row(
        "SELECT count(*) FROM (SELECT 1 FROM stationary_items WHERE reset_id=?1 LIMIT ?2)",
        params![reset_id, roots + 1],
        |r| r.get(0),
    )?;
    ensure!(roots == stored, "orphan stationary items");
    Ok(count)
}

/// Returns public local extension slots for eager publication in `reset_id`.
///
/// Reads `db` using `definitions` after the startup inventory scan has reserved
/// identities. Passive troughs remain unpublished. Returns an empty list
/// when the operator registered no public containers.
///
/// # Errors
///
/// Rejects invalid container or item rows, excessive counts and SQLite failures.
pub(crate) fn stationary_containers(
    db: &Connection,
    reset_id: i32,
    definitions: &Definitions,
) -> anyhow::Result<Vec<Stationary>> {
    let mut containers = Vec::new();
    scan(db, reset_id, definitions, true, |entry, _| {
        containers.push(entry);
        Ok(())
    })?;
    Ok(containers)
}

/// Reserves a positive, server-selected identity on `db` in the active `reset_id`.
///
/// # Errors
///
/// Fails after sixteen collisions or on any database error. Reservations
/// roll back with the surrounding initialization transaction.
fn mint(db: &Connection, reset_id: i32) -> anyhow::Result<ItemId> {
    let mut allocate = db.prepare_cached(
        "INSERT INTO temp.inventory_ids(reset_id,item_id)
         VALUES(?1,1+abs(random()%2147483647))
         ON CONFLICT(reset_id,item_id) DO NOTHING RETURNING item_id",
    )?;
    for _ in 0..16 {
        if let Some(id) = allocate
            .query_row([reset_id], |row| row.get(0))
            .optional()?
        {
            return Ok(ItemId(id));
        }
    }
    anyhow::bail!("could not reserve a unique loot identity")
}

/// Retrieves an exact map `target` in `reset_id`, rolling only on first access.
///
/// The dedicated worker owns `db` and resolves the storage profile and capacity
/// independently of the caller. The world seed never leaves the database worker.
/// Server `definitions` supply canonical records for every rolled item.
///
/// # Errors
///
/// Rejects absent map metadata, incompatible persistent state, a world change,
/// unresolved definitions and SQLite errors. A failed initialization commits
/// neither the slot nor any of its item identities.
pub(crate) fn discover(
    db: &mut Connection,
    reset_id: i32,
    target: Container,
    definitions: &Definitions,
) -> anyhow::Result<Stationary> {
    let Container::Object {
        square: [x, y, z],
        object,
        index,
    } = target
    else {
        anyhow::bail!("invalid map storage endpoint")
    };
    let (slot, eligible) = world::storage::lookup_with_policy([x, y, z], object, index)
        .context("unknown map storage endpoint")?;
    let mut state = Stationary {
        target,
        capacity: slot.capacity,
        contents: Vec::new(),
    };
    let key = state.key(reset_id)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (seed, created): (i64, u32) = tx.query_row(
        "SELECT seed,created_at FROM world_state WHERE id=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    ensure!(
        world::World::new(seed.cast_unsigned(), created).reset_id == reset_id,
        "stale world reset"
    );
    let current:Option<(u8,u8)>=tx.prepare_cached(
        "SELECT capacity,initialized FROM stationary_containers WHERE reset_id=?1 AND x=?2 AND y=?3
         AND z=?4 AND object_index=?5 AND container_index=?6")?
        .query_row(key,|row|Ok((row.get(0)?,row.get(1)?))).optional()?;
    if let Some((capacity, initialized)) = current {
        ensure!(initialized == 1, "uninitialized persisted slot");
        state.capacity = capacity;
        state.read_contents(&tx, reset_id, definitions)?;
    } else {
        let changed=tx.prepare_cached(
            "INSERT INTO stationary_containers(reset_id,x,y,z,object_index,container_index,capacity,initialized)
             SELECT ?1,?2,?3,?4,?5,?6,?7,1
             WHERE NOT EXISTS (SELECT 1 FROM floor_drops WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4)")?
             .execute(params![reset_id,x,y,z,object,index,slot.capacity])?;
        ensure!(changed == 1, "map slot conflicts with floor state");
        // A declared slot permits storage but cannot imply a loot table.
        // Persist the empty first visit under the same reservation.
        if !eligible {
            state.validate(None)?;
            tx.commit()?;
            return Ok(state);
        }
        for kind in world::loot::roll_with_supplies(
            seed.cast_unsigned(),
            [x, y, z],
            object,
            index,
            slot.profile,
            slot.capacity,
            definitions.plain.keys(),
        ) {
            let item = Clothing::loot(mint(&tx, reset_id)?, kind, definitions)?;
            insert(&tx, key, &item)?;
            state.contents.push(item);
        }
        if state.contents.len() < usize::from(slot.capacity)
            && definitions.clothing.contains_key("AlarmClock2")
            && let Some((hour, minute)) = world::loot::alarm_clock(
                seed.cast_unsigned(),
                [x, y, z],
                object,
                index,
                slot.profile,
            )
        {
            let alarm = protocol::character::Alarm {
                hour,
                minute,
                enabled: false,
                suppressed: -1,
            };
            let item = Clothing::alarm_clock(mint(&tx, reset_id)?, alarm, definitions)?;
            insert(&tx, key, &item)?;
            state.contents.push(item);
        }
        if state.contents.len() < usize::from(slot.capacity)
            && let Some(kind) = world::loot::flashlight(
                seed.cast_unsigned(),
                [x, y, z],
                object,
                index,
                slot.profile,
            )
            && definitions.clothing.contains_key(kind)
        {
            let item = Clothing::loot(mint(&tx, reset_id)?, kind, definitions)?;
            insert(&tx, key, &item)?;
            state.contents.push(item);
        }
        if definitions.clothing.contains_key("Plank")
            && let Some((bundle, weight)) = world::loot::construction(
                seed.cast_unsigned(),
                [x, y, z],
                object,
                index,
                slot.profile,
            )
            && !world::storage::clothing_rack([x, y, z], object, index)
            && state.contents.len() + bundle.len() <= usize::from(slot.capacity)
            && state
                .contents
                .iter()
                .map(|item| u32::from(item.weight_milli()))
                .sum::<u32>()
                + u32::from(weight)
                <= 1000 * u32::from(slot.capacity)
        {
            let mut actual = 0_u32;
            for kind in bundle {
                let item = Clothing::loot(mint(&tx, reset_id)?, kind, definitions)?;
                actual += u32::from(item.weight_milli());
                insert(&tx, key, &item)?;
                state.contents.push(item);
            }
            ensure!(
                actual == u32::from(weight),
                "construction bundle weight mismatch"
            );
        }
        state.validate(None)?;
    }
    tx.commit()?;
    if current.is_none() {
        tracing::debug!(reset_id,x,y,z,object,index,profile=?slot.profile,items=state.contents.len(),
            version=world::loot::VERSION,supplies_version=world::loot::SUPPLIES_VERSION,
            "initialized stationary loot");
    }
    Ok(state)
}

/// Reserves existing contents and initializes requested loot once in `reset_id`.
///
/// The caller owns the startup transaction on `db`. All character and floor
/// identities must already be reserved. New bags use `definitions` and free
/// positive IDs from the same world. Returns the number of registered containers,
/// total stored instances after initialization and newly generated roots.
///
/// # Errors
///
/// Rejects duplicate instances, exhausted IDs, incompatible records and failed
/// writes. The caller must roll back the registration flags and reservations.
pub(super) fn restore(
    db: &Connection,
    reset_id: i32,
    definitions: &Definitions,
) -> anyhow::Result<(usize, usize, usize)> {
    let collision: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM stationary_containers s JOIN floor_drops f
         USING(reset_id,x,y,z) WHERE s.reset_id=?1)",
        [reset_id],
        |row| row.get(0),
    )?;
    ensure!(
        !collision,
        "stationary object conflicts with persisted floor placement"
    );
    let mut seeds = Vec::new();
    let mut instances = 0;
    let count = scan(db, reset_id, definitions, false, |entry, seed| {
        for id in entry.contents.iter().flat_map(Clothing::ids) {
            reserve(db, reset_id, id)?;
            instances += 1;
        }
        if seed {
            seeds.push(entry.key(reset_id)?);
        }
        Ok(())
    })?;
    if !seeds.is_empty() {
        let mut next = 1_i32;
        let parts = super::cargo::saved_parts(db, reset_id)?;
        let mut occupied =
            db.prepare_cached("SELECT 1 FROM temp.inventory_ids WHERE reset_id=?1 AND item_id=?2")?;
        for key in &seeds {
            while parts.as_ref().is_some_and(|range| range.contains(&next))
                || occupied.exists([reset_id, next])?
            {
                next = next
                    .checked_add(1)
                    .context("inventory identity space exhausted")?;
            }
            let item = Clothing::schoolbag(ItemId(next), definitions)?;
            reserve(db, reset_id, item.id())?;
            insert(db, *key, &item)?;
        }
    }
    db.execute(
        "UPDATE stationary_containers SET initialized=1 WHERE reset_id=?1 AND initialized=0",
        [reset_id],
    )?;
    Ok((count, instances + seeds.len(), seeds.len()))
}

/// Moves one authorized `moved` tree between `player` and a stationary `source`.
///
/// Uses `previous` and `next` as complete server saves in `reset_id`. The item
/// leaves the container when it is a direct child and enters otherwise. The
/// transaction on `db` preserves the most recent movement checkpoint.
///
/// # Errors
///
/// Rejects conflicts, inconsistent transfers, exceeded capacity and database
/// failures without committing either owner's changes.
pub(crate) fn replace_stationary(
    db: &mut Connection,
    player: PlayerId,
    reset_id: i32,
    previous: &[u8],
    next: &[u8],
    source: &Stationary,
    moved: &Clothing,
) -> anyhow::Result<()> {
    replace(
        db,
        player,
        reset_id,
        previous,
        next,
        Some(Transfer::Stationary { source, moved }),
    )
}

#[cfg(test)]
#[path = "../../../tests/unit/profiles/inventory/tool_loot.rs"]
mod tool_tests;
