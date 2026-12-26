//! Additional signed-floor bindings and durable storage for timed window actions.

use super::{Connection, Object, Square, params};
use anyhow::ensure;
use rusqlite::Transaction;
use world::geometry::{WindowPlacement, window_placement};

/// Resolves an extra `object` using the exact ordinal and signed elevation.
pub(super) fn resolve(object: Object) -> Option<WindowPlacement> {
    let Square { x, y, z } = object.square;
    window_placement([x, y, i32::from(z)], object.index).filter(|site| site.active.is_some())
}

/// Selects an independent impact destination for a `secondary` corner pane.
///
/// The legacy table has a unique key on XYZ alone. A second object at
/// the same XYZ needs a different row without changing existing saves.
pub(super) fn impact_insert(secondary: bool) -> &'static str {
    if secondary {
        "INSERT INTO level_corner_impacts(reset_id,x,y,z,object_index,reversed,target_x,target_y,clear)
         SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9 FROM characters WHERE player_id=?10 AND reset_id=?1 AND slot=0"
    } else {
        "INSERT INTO level_window_impacts(reset_id,x,y,z,object_index,reversed,target_x,target_y,clear)
         SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9 FROM characters WHERE player_id=?10 AND reset_id=?1 AND slot=0"
    }
}

/// Creates the supplementary tables on the startup owner of `db`.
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
         CREATE TABLE IF NOT EXISTS level_corner_impacts(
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
          UNIQUE(reset_id,x,y,z,object_index)
         ) STRICT;
         CREATE TABLE IF NOT EXISTS window_landing_furniture(
          reset_id INTEGER NOT NULL,
          x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
          y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
          z INTEGER NOT NULL CHECK(z BETWEEN -32 AND 31),
          object_index INTEGER NOT NULL CHECK(object_index BETWEEN 0 AND 126),
          origin_x INTEGER NOT NULL CHECK(origin_x BETWEEN 0 AND 65535),
          origin_y INTEGER NOT NULL CHECK(origin_y BETWEEN 0 AND 65535),
          origin_z INTEGER NOT NULL CHECK(origin_z BETWEEN -32 AND 31),
          version INTEGER NOT NULL CHECK(version>=0 AND version%2=0),
          PRIMARY KEY(reset_id,x,y,z,object_index)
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
