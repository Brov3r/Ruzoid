//! Additional signed-floor bindings and durable storage for timed window actions.

use super::{Connection, Object, Square, params};
use anyhow::ensure;
use rusqlite::Transaction;
use world::geometry::{FloorWindow, floor_window};

/// Resolves an extra `object` using the exact ordinal and signed elevation.
pub(super) fn resolve(object: Object) -> Option<FloorWindow> {
    let Square { x, y, z } = object.square;
    floor_window([x, y, i32::from(z)], object.index)
}

/// Creates the two supplementary tables on the startup owner of `db`.
///
/// The legacy schema and every existing ground record remain untouched.
/// The only supported activation is a confirmed, unlocked, intact opening.
///
/// # Errors
///
/// Propagates storage failures. Previously created tables remain intact.
pub(super) fn prepare(db: &Connection) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS level_window_impacts(
          revision INTEGER PRIMARY KEY,
          reset_id INTEGER NOT NULL,
          x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
          y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
          z INTEGER NOT NULL CHECK(z BETWEEN -32 AND 31),
          object_index INTEGER NOT NULL CHECK(object_index BETWEEN 0 AND 126),
          reversed INTEGER NOT NULL CHECK(reversed IN (0,1)),
          target_x INTEGER NOT NULL CHECK(target_x BETWEEN 0 AND 65535),
          target_y INTEGER NOT NULL CHECK(target_y BETWEEN 0 AND 65535),
          clear INTEGER NOT NULL CHECK(clear IN (0,1)),
          UNIQUE(reset_id,x,y,z)
         ) STRICT;
         CREATE TABLE IF NOT EXISTS level_window_controls(
          reset_id INTEGER NOT NULL,
          x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
          y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
          z INTEGER NOT NULL CHECK(z BETWEEN -32 AND 31),
          object_index INTEGER NOT NULL CHECK(object_index BETWEEN 0 AND 126),
          open INTEGER NOT NULL CHECK(open IN (0,1)),
          health INTEGER NOT NULL CHECK(health IN (0,50)),
          curtain_open INTEGER CHECK(curtain_open IN (0,1)),
          revision INTEGER NOT NULL CHECK(revision>=1),
          CHECK(health=50 OR open=0),
          PRIMARY KEY(reset_id,x,y,z)
         ) STRICT;",
    )?;
    Ok(())
}

/// Checks that no legacy ground record at `square` shadows `reset` in `tx`.
///
/// # Errors
///
/// Rejects foreign controls or impacts inserted since startup, or a failed read.
pub(super) fn unclaimed(tx: &Transaction<'_>, reset: i32, square: Square) -> anyhow::Result<()> {
    if square.z != 0 {
        return Ok(());
    }
    let present: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM window_controls WHERE reset_id=?1 AND x=?2 AND y=?3
         UNION ALL SELECT 1 FROM window_locks WHERE reset_id=?1 AND x=?2 AND y=?3
         UNION ALL SELECT 1 FROM smashed_windows WHERE reset_id=?1 AND x=?2 AND y=?3
         UNION ALL SELECT 1 FROM smashed_windows_over_beds WHERE reset_id=?1 AND x=?2 AND y=?3
         UNION ALL SELECT 1 FROM window_impacts WHERE reset_id=?1 AND x=?2 AND y=?3
         UNION ALL SELECT 1 FROM shopfront_impacts WHERE reset_id=?1 AND x=?2 AND y=?3)",
        params![reset, square.x, square.y],
        |row| row.get(0),
    )?;
    ensure!(!present, "duplicate ground window entry");
    Ok(())
}
