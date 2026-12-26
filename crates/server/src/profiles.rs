//! Durable primary characters owned by authenticated accounts, scoped to a world.
use crate::accounts::PlayerId;
use anyhow::{Context, ensure};
use protocol::{character, equipment::ItemId, login::PlayerSlot, profile::Reply};
use rusqlite::{Connection, OptionalExtension, params};
use tokio::sync::oneshot;

pub(crate) mod authors;
#[path = "profiles/inventory/building.rs"]
pub(crate) mod building;
mod inventory;
pub(crate) mod trade;
pub(crate) mod wound;
/// Direct floor inspection for transaction tests without startup admission.
#[cfg(test)]
pub(crate) use inventory::floor_drops;
/// Atomic inventory snapshots and bounded world item storage on the SQLite worker.
pub(crate) use inventory::{
    Cargo, FloorDrop, MAX_SQUARE_DROPS, MAX_WORLD_DROPS, Recipe, Stationary, cargo_items, discover,
    pickup_inventory, register_station, replace_cargo, replace_carton, replace_craft,
    replace_floor_bag, replace_stationary, reserve, restore_cartons, restore_inventory,
    save_inventory, stationary_containers,
};

/// Creates the character store on the migrated `db` before network startup.
///
/// # Errors
///
/// Propagates schema errors. Existing characters are never replaced.
pub(crate) fn initialize(db: &Connection) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS characters (
        player_id INTEGER NOT NULL REFERENCES players(id),
        reset_id INTEGER NOT NULL,
        slot INTEGER NOT NULL CHECK(slot=0),
        version INTEGER NOT NULL CHECK(version=253),
        x REAL NOT NULL CHECK(x>=0 AND x<65536),
        y REAL NOT NULL CHECK(y>=0 AND y<65536),
        z REAL NOT NULL CHECK(z BETWEEN -32 AND 31),
        character BLOB NOT NULL CHECK(length(character) BETWEEN 1 AND 32768),
        created_at INTEGER NOT NULL DEFAULT (unixepoch()),
        PRIMARY KEY(player_id,reset_id,slot)
    ) STRICT;",
    )?;
    db.prepare(
        "SELECT player_id, reset_id, slot, version, x, y, z, character, created_at
        FROM characters LIMIT 0",
    )?;
    inventory::initialize(db)?;
    authors::initialize(db)?;
    trade::initialize(db)?;
    Ok(())
}

/// A new primary player, already validated and serialized by the server.
pub(crate) struct NewPlayer {
    /// Server-selected tile center and floor.
    position: [f32; 3],
    /// Version-253 record generated from the editor submission.
    bytes: Vec<u8>,
    /// Generated identities, including bag contents, reserved before publishing creation.
    items: Vec<ItemId>,
}

/// Keeps the generated character and its identity reservations in a single job.
impl NewPlayer {
    /// Takes the generated `bytes` at `position` and the `inventory` parsed from them.
    ///
    /// Only instance IDs cross the queue separately. The live inventory stays with the join.
    pub(crate) fn new(
        position: [f32; 3],
        bytes: Vec<u8>,
        inventory: &character::Inventory,
    ) -> Self {
        Self {
            position,
            bytes,
            items: inventory.ids().collect(),
        }
    }
}

/// A bounded primary save with matching SQLite and serialized coordinates.
struct StoredCharacter {
    /// Account name for the profile response.
    name: String,
    /// World coordinates extracted from the serialized player.
    position: [f32; 3],
    /// Original version-253 player data, including opaque inventory state.
    bytes: Vec<u8>,
    /// Creation time in Unix seconds used to detect a replaced character.
    created_at: i64,
}

/// Checks that `position` lies inside the supported horizontal and floor ranges.
///
/// # Errors
///
/// Rejects non-finite coordinates and positions outside the world.
fn validate_position(position: [f32; 3]) -> anyhow::Result<()> {
    let [x, y, z] = position;
    ensure!(
        (0.0..65536.0).contains(&x) && (0.0..65536.0).contains(&y) && (-32.0..=31.0).contains(&z),
        "character position outside the world"
    );
    Ok(())
}

/// Reads the primary character for `player` in world `reset_id` from `db`.
///
/// Returns `None` if the account has no such character. SQLite bounds both
/// variable-length fields before the worker copies them into memory.
///
/// # Errors
///
/// Rejects failed queries, unsupported versions, malformed fields and coordinates
/// that disagree with the serialized save or exceed the world bounds.
fn load_character(
    db: &Connection,
    player: PlayerId,
    reset_id: i32,
) -> anyhow::Result<Option<StoredCharacter>> {
    let mut stmt = db.prepare_cached(
        "SELECT c.x,c.y,c.z,c.version,length(c.character),
        CASE WHEN length(c.character) BETWEEN 1 AND 32768 THEN c.character END,
        CASE WHEN length(CAST(p.username AS BLOB)) BETWEEN 1 AND 128 THEN p.username END,
        c.created_at
        FROM characters c JOIN players p ON p.id=c.player_id
        WHERE c.player_id=?1 AND c.reset_id=?2 AND c.slot=0",
    )?;
    let row = stmt
        .query_row(params![player.0, reset_id], |r| {
            Ok((
                [r.get::<_, f64>(0)?, r.get(1)?, r.get(2)?],
                r.get::<_, i32>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, Vec<u8>>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
            ))
        })
        .optional()?;
    let Some((columns, version, size, bytes, name, created_at)) = row else {
        return Ok(None);
    };
    ensure!(
        version == 253 && usize::try_from(size)? == bytes.len(),
        "incompatible saved character"
    );
    let stored = bytes.get(10..22).context("incomplete player position")?;
    let mut position = [0.0; 3];
    for (value, raw) in position.iter_mut().zip(stored.as_chunks::<4>().0) {
        *value = f32::from_be_bytes(*raw);
    }
    validate_position(position)?;
    // Narrowing the SQLite values to binary32 would hide small discrepancies.
    ensure!(
        position.map(f64::from) == columns,
        "saved position mismatch"
    );
    Ok(Some(StoredCharacter {
        name,
        position,
        bytes,
        created_at,
    }))
}

/// Saves `position` for `player` in world `reset_id` on the SQLite worker.
///
/// Updates the three columns and the big-endian coordinates in slot zero in
/// one statement on `db`. All other bytes, including facing and equipment,
/// stay unchanged. A concurrent modification invalidates the update.
///
/// # Errors
///
/// Returns an error without replacing the save if the position is invalid,
/// the original character is missing, malformed or stale, or SQLite fails.
pub(crate) fn save_position(
    db: &Connection,
    player: PlayerId,
    reset_id: i32,
    position: [f32; 3],
) -> anyhow::Result<()> {
    validate_position(position)?;
    let stored = load_character(db, player, reset_id)?.context("missing primary character")?;
    update_position(db, player, reset_id, &stored, position)
}

/// Departing generation's final survival time, independent of staged inventory.
pub(crate) struct Survival {
    /// Absolute in-game hours lived through this membership.
    pub(crate) hours: f64,
    /// Session dictionary for verifying the latest committed profile.
    pub(crate) definitions: std::sync::Arc<character::Definitions>,
}

/// Applies the clock only after earlier inventory jobs have finished.
impl Survival {
    /// Updates the most recent primary slot for `player` in world `reset` on `db`.
    ///
    /// The listener fences the next read until this checkpoint is queued.
    /// Reconstruct the save on the worker so the departing tick cannot roll
    /// back an item, wound or position still in the worker queue.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent, stale, unsupported or absent profiles, decreasing
    /// clocks and database failures without replacing the slot.
    pub(crate) fn save(self, db: &Connection, player: PlayerId, reset: i32) -> anyhow::Result<()> {
        let stored = load_character(db, player, reset)?.context("missing departing character")?;
        let mut inventory = character::Inventory::from_character(&stored.bytes, &self.definitions)?;
        ensure!(
            inventory.to_character()? == stored.bytes,
            "inconsistent departing character"
        );
        inventory.set_hours_survived(self.hours)?;
        let changed = db
            .prepare_cached(
                "UPDATE characters SET character=?1 WHERE player_id=?2 AND reset_id=?3
             AND slot=0 AND version=253 AND character=?4 AND created_at=?5",
            )?
            .execute(params![
                inventory.to_character()?,
                player.0,
                reset,
                stored.bytes,
                stored.created_at
            ])?;
        ensure!(changed == 1, "stale departing character");
        Ok(())
    }
}

/// Replaces the coordinates with validated `position` only if `stored` is current.
///
/// The comparison on `db` includes the full saved bytes for `player` and
/// `reset_id` so that an intervening equipment change is preserved.
///
/// # Errors
///
/// Rejects invalid headers, stale snapshots and failed SQLite statements.
fn update_position(
    db: &Connection,
    player: PlayerId,
    reset_id: i32,
    stored: &StoredCharacter,
    position: [f32; 3],
) -> anyhow::Result<()> {
    ensure!(
        stored.bytes.len() >= 28 && stored.bytes.starts_with(&[1, 1]),
        "incompatible player header"
    );
    let mut updated = stored.bytes.clone();
    updated
        .get_mut(10..22)
        .context("incomplete player position")?
        .copy_from_slice(position.map(f32::to_be_bytes).as_flattened());
    let [x, y, z] = position;
    let [old_x, old_y, old_z] = stored.position;
    let changed = db
        .prepare_cached(
            "UPDATE characters SET x=?1,y=?2,z=?3,character=?4
            WHERE player_id=?5 AND reset_id=?6 AND slot=0 AND version=253
            AND x=?7 AND y=?8 AND z=?9 AND character=?10 AND created_at=?11",
        )?
        .execute(params![
            x,
            y,
            z,
            updated,
            player.0,
            reset_id,
            old_x,
            old_y,
            old_z,
            stored.bytes,
            stored.created_at
        ])?;
    ensure!(changed == 1, "stale character checkpoint");
    Ok(())
}

/// One lookup or insert queued to the connection-owning database worker.
pub(crate) struct Job {
    /// Identity from password admission. Never supplied by a game message.
    pub(crate) player: PlayerId,
    /// Stable reset identifier of the current world.
    pub(crate) reset_id: i32,
    /// An absent value requests a read. A present value requests one insert.
    pub(crate) create: Option<NewPlayer>,
    /// Per-session return path. Closing the channel cannot redirect a response.
    pub(crate) result: oneshot::Sender<Answer>,
}

/// A fully encoded ordered response prepared on the worker.
pub(crate) enum Answer {
    /// Primary lookup and whether the client must ask about slot one.
    Profile {
        /// Profile response ready for the transport.
        packet: Vec<u8>,
        /// True for a live character.
        present: bool,
    },
    /// Creation response prepared before and released after the commit.
    Created(
        /// Complete game envelope.
        Vec<u8>,
    ),
}

/// Blocking operations on the existing SQLite owner.
impl Job {
    /// Executes this request on `db` and delivers at most one result.
    ///
    /// An accepted creation survives a disconnect. A stale read is cancelled.
    /// Storage failures close only the requesting session through its channel.
    pub(crate) fn run(self, db: &Connection) {
        if self.create.is_none() && self.result.is_closed() {
            return;
        }
        match self.execute(db) {
            Ok(reply) => {
                if self.result.send(reply).is_err() {
                    tracing::debug!("profile session ended before database reply");
                }
            }
            Err(error) => {
                tracing::error!(%error,player_id=self.player.0,"character storage failed")
            }
        }
    }

    /// Reads or inserts this account's primary character on `db`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent records, duplicate creation, item ID collisions
    /// and failed statements. A failed insert rolls back all new reservations.
    fn execute(&self, db: &Connection) -> anyhow::Result<Answer> {
        let id = self.player.0;
        if let Some(new) = &self.create {
            let [x, y, z] = new.position;
            let response = character::created(&new.bytes)?;
            let tx = db.unchecked_transaction()?;
            for &item in &new.items {
                inventory::reserve(&tx, self.reset_id, item)?;
            }
            tx.execute(
                "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
                VALUES(?1,?2,0,253,?3,?4,?5,?6)",
                params![id, self.reset_id, x, y, z, new.bytes],
            )?;
            tx.commit()?;
            tracing::info!(player_id = id, slot = 0, "character saved");
            return Ok(Answer::Created(response));
        }
        let (packet, present) = match load_character(db, self.player, self.reset_id)? {
            None => (Reply::Absent(PlayerSlot(0)).encode()?, false),
            Some(stored) => (
                Reply::Present {
                    position: stored.position,
                    name: &stored.name,
                    character: &stored.bytes,
                }
                .encode()?,
                true,
            ),
        };
        Ok(Answer::Profile { packet, present })
    }
}

#[cfg(test)]
#[path = "../tests/unit/profiles.rs"]
mod tests;
