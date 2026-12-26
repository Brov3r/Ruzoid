//! Trusted ground-floor snapshots validated on the startup worker.

use super::{Body, Connection, HashMap, Object, Square, chunk};
use anyhow::ensure;
use protocol::terrain::{LockState, object_locks};

/// Reads a strict integer flag from `column` of `row`.
///
/// # Errors
///
/// Rejects SQL errors and values outside the two wire states.
fn flag(row: &rusqlite::Row<'_>, column: usize) -> anyhow::Result<bool> {
    let value: u8 = row.get(column)?;
    ensure!(value <= 1, "invalid saved object flag in column {column}");
    Ok(value == 1)
}

/// Loads explicit lock values in `db` for `reset` and the `verified` broken panes.
///
/// The returned map holds one response per occupied chunk. Only chunks with
/// an explicitly operable door also keep typed entries in `controls`.
///
/// # Errors
///
/// Rejects inconsistent addresses, flags, duplicate hosts and unencodable states.
/// The empty door table may be created even if a later record fails.
pub(super) fn load(
    db: &Connection,
    reset: i32,
    mut verified: HashMap<Square, i16>,
    controls: &mut super::doors::Controls,
) -> anyhow::Result<HashMap<[i32; 2], Body>> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS door_states(
            reset_id INTEGER NOT NULL,
            x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 32767),
            y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
            object_index INTEGER NOT NULL CHECK(object_index IN (2,3)),
            open INTEGER NOT NULL CHECK(open IN (0,1)),
            locked INTEGER NOT NULL CHECK(locked IN (0,1)),
            locked_by_key INTEGER NOT NULL CHECK(locked_by_key IN (0,1)),
            key_id INTEGER NOT NULL CHECK(key_id BETWEEN -1 AND 2147483647),
            CHECK(open+locked<=1 AND locked_by_key<=locked),
            PRIMARY KEY(reset_id,x,y)
        ) STRICT;",
    )?;
    // Ordering across both classes matches IsoChunk's ground-floor traversal.
    let mut query = db.prepare(
        "SELECT x,y,object_index,locked,0 AS door,0,0,-1 FROM window_locks WHERE reset_id=?1
         UNION ALL
         SELECT x,y,object_index,locked,1,open,locked_by_key,key_id FROM door_states WHERE reset_id=?1
         ORDER BY y,x",
    )?;
    let mut rows = query.query([reset])?;
    let mut chunks: HashMap<_, Vec<_>> = HashMap::new();
    while let Some(row) = rows.next()? {
        let square = Square {
            x: row.get(0)?,
            y: row.get(1)?,
            z: 0,
        };
        let index = row.get(2)?;
        let locked = flag(row, 3)?;
        let state = if flag(row, 4)? {
            ensure!(
                world::geometry::ordinary_door([square.x, square.y, 0], index),
                "unsupported saved door at {square:?}, index {index}"
            );
            LockState::Door {
                open: flag(row, 5)?,
                locked,
                locked_by_key: flag(row, 6)?,
                key_id: row.get(7)?,
            }
        } else {
            ensure!(
                verified.remove(&square) == Some(index),
                "inconsistent saved window lock at {square:?}"
            );
            LockState::Window(locked)
        };
        let entries = chunks.entry(chunk(square)).or_default();
        ensure!(entries.len() < 64, "too many saved objects at {square:?}");
        entries.push((Object { square, index }, state));
    }
    let mut snapshots = HashMap::with_capacity(chunks.len());
    controls.load(db, reset, &chunks)?;
    for (key, states) in chunks {
        snapshots.insert(key, object_locks(key, &states)?.into());
    }
    Ok(snapshots)
}
