//! Inventory snapshots and world drops committed together on the SQLite worker.

use super::{PlayerId, load_character};
use anyhow::{Context, ensure};
use protocol::{
    equipment::{Item, ItemId},
    objects::{Square, floor_item},
};
use rusqlite::{Connection, TransactionBehavior, params};
use std::collections::{HashMap, HashSet};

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

/// Creates and checks auxiliary floor storage on `db` before admission.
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
        CREATE INDEX IF NOT EXISTS floor_by_square ON floor_drops(reset_id,x,y,z);",
    )?;
    db.prepare("SELECT id,reset_id,item_id,x,y,z,record,body FROM floor_drops LIMIT 0")?;
    Ok(())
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
    /// Rebuilds the message with the protocol encoder before storage or publication.
    ///
    /// The caller separately validates definitions against the world's dictionary.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent identities, sizes, coordinates and placement data.
    fn validate(&self) -> anyhow::Result<()> {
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
        let index = i32::from_be_bytes(field(&self.body, 50 + n)?);
        ensure!(
            floor_item(item, self.square, index, offset, age)? == self.body,
            "inconsistent floor envelope"
        );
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
             WHERE (SELECT count(*) FROM floor_drops WHERE reset_id=?1) < ?8
               AND (SELECT count(*) FROM floor_drops
                    WHERE reset_id=?1 AND x=?3 AND y=?4 AND z=?5) < ?9",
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
        ensure!(changed == 1, "floor storage full");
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
    for bytes in [previous, next] {
        ensure!(
            (28..=32768).contains(&bytes.len()) && bytes.starts_with(&[1, 1]),
            "incompatible inventory save"
        );
    }
    if let Some(entry) = drop {
        entry.validate()?;
        // Each supported starter instance has its own one-item group.
        let mut group = 1_i32.to_be_bytes().to_vec();
        group.extend(i32::try_from(entry.record.len())?.to_be_bytes());
        group.extend_from_slice(&entry.record);
        ensure!(
            previous.windows(group.len()).any(|row| row == group)
                && !next.windows(group.len()).any(|row| row == group),
            "drop does not remove its inventory record"
        );
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let stored = load_character(&tx, player, reset_id)?.context("missing inventory owner")?;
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
    if let Some(entry) = drop {
        entry.insert(&tx, reset_id)?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/profiles/inventory.rs"]
mod tests;
