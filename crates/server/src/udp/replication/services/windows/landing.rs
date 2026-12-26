//! Furniture-dependent glass placement on verified one-tile floors.

use super::{Connection, Pair, Square, params};
use crate::udp::replication::items::Store;
use anyhow::{Context, ensure};
use rusqlite::{OptionalExtension, Transaction};
use world::furniture::{Address, Location, State, allowed, blocks_glass};

/// Exact occupant of a movable landing at the instant of an approved strike.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Support {
    /// The landing is outside the movable furniture catalog.
    Fixed,
    /// A player may install furniture here but none is present.
    Vacant,
    /// The comparison key of the object currently placed here.
    Occupied {
        /// Identity of the original storage object.
        origin: Address,
        /// Zero on the initial map or an even placement revision.
        version: u64,
    },
}

/// Returns the only supported storage address on a movable `tile`.
fn address(tile: Square) -> Address {
    Address {
        square: [tile.x, tile.y, i32::from(tile.z)],
        object: 1,
    }
}

/// Checks a recorded or live revision at `tile` before using its collision.
impl Support {
    /// Resolves `state` for `tile` or rejects an unexpected destination.
    fn live(tile: Square, state: Option<State>) -> Option<Self> {
        let Some(state) = state else {
            return Some(Self::Vacant);
        };
        if state.location != Location::Placed(address(tile)) {
            return None;
        }
        Some(Self::Occupied {
            origin: state.origin,
            version: state.version,
        })
    }

    /// Returns whether `tile` can receive glass with this occupant.
    fn clear(self, tile: Square) -> Option<bool> {
        let here = address(tile);
        match self {
            Self::Fixed => None,
            Self::Vacant => (allowed(here) || blocks_glass(here).is_some()).then_some(true),
            Self::Occupied { origin, version }
                if version.is_multiple_of(2)
                    && (origin == here || (version > 0 && allowed(here))) =>
            {
                Some(!blocks_glass(origin)?)
            }
            _ => None,
        }
    }
}

/// Binds the glass decision to the exact furniture revision on a variable surface.
impl Pair {
    /// Samples `store` once before policy and again before work submission.
    ///
    /// A concurrent furniture transaction makes the landing unavailable.
    pub(super) fn surveyed(mut self, store: &Store) -> Option<Self> {
        if self.support != Support::Fixed {
            self.support =
                Support::live(self.opposite, store.window_occupant(self.opposite).ok()?)?;
            self.clear = self.support.clear(self.opposite)?;
        }
        Some(self)
    }

    /// Checks the exact furniture revision in `tx` and stores its history for `reset`.
    ///
    /// # Errors
    ///
    /// Rejects stale occupancy, inconsistent glass eligibility or SQLite
    /// failures. The caller rolls back the entire impact transaction.
    pub(super) fn save_surface(self, tx: &Transaction<'_>, reset: i32) -> anyhow::Result<()> {
        if self.support == Support::Fixed {
            return Ok(());
        }
        ensure!(
            current(tx, reset, self.opposite)? == self.support
                && self.support.clear(self.opposite) == Some(self.clear),
            "window landing changed"
        );
        if let Support::Occupied { origin, version } = self.support {
            let Square { x, y, z } = self.window.square;
            let [a, b, c] = origin.square;
            tx.execute(
                "INSERT INTO window_landing_furniture(reset_id,x,y,z,object_index,origin_x,origin_y,origin_z,version)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![reset,x,y,z,self.window.index,a,b,c,i64::try_from(version)?])?;
        }
        Ok(())
    }

    /// Resolves a historical landing against `db` for the active `reset`.
    ///
    /// A pickup after the strike cannot change whether glass fell then.
    /// Replacing furniture on top of loose glass is never supported.
    ///
    /// # Errors
    ///
    /// Rejects impossible origins, future revisions, changed placement at
    /// the same revision, inconsistent occupancy and malformed evidence.
    pub(super) fn restored(mut self, db: &Connection, reset: i32) -> anyhow::Result<Self> {
        if self.support == Support::Fixed {
            return Ok(self);
        }
        let Square { x, y, z } = self.window.square;
        self.support = db
            .query_row(
                "SELECT origin_x,origin_y,origin_z,version FROM window_landing_furniture
             WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5",
                params![reset, x, y, z, self.window.index],
                decode,
            )
            .optional()?
            .unwrap_or(Support::Vacant);
        self.clear = self
            .support
            .clear(self.opposite)
            .context("invalid landing record")?;
        let now = current(db, reset, self.opposite)?;
        if now != self.support {
            if let Support::Occupied { origin, version } = self.support {
                let [a, b, c] = origin.square;
                let later: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM cartons WHERE reset_id=?1 AND origin_x=?2
                     AND origin_y=?3 AND origin_z=?4 AND origin_object=1 AND version>?5)",
                    params![reset, a, b, c, i64::try_from(version)?],
                    |row| row.get(0),
                )?;
                ensure!(later, "unexplained window landing revision");
            }
            ensure!(
                !self.clear || now == Support::Vacant,
                "furniture placed on committed glass"
            );
        }
        Ok(self)
    }
}

/// Decodes the original XYZ and placement version in a `row`.
///
/// # Errors
///
/// Rejects invalid SQLite values or a negative version.
fn decode(row: &rusqlite::Row<'_>) -> rusqlite::Result<Support> {
    let revision: i64 = row.get(3)?;
    Ok(Support::Occupied {
        origin: Address {
            square: [row.get(0)?, row.get(1)?, row.get(2)?],
            object: 1,
        },
        version: u64::try_from(revision)
            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(3, revision))?,
    })
}

/// Resolves current occupancy of `tile` from the movement rows of `reset` in `db`.
///
/// A base carton remains in its original slot only until its first revision.
///
/// # Errors
///
/// Rejects invalid addresses, malformed revisions and query errors.
fn current(db: &Connection, reset: i32, tile: Square) -> anyhow::Result<Support> {
    let origin = address(tile);
    let [x, y, z] = origin.square;
    let placed = db
        .query_row(
            "SELECT origin_x,origin_y,origin_z,version,object_index=1 AND origin_object=1
             FROM cartons WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4",
            params![reset, x, y, z],
            |row| Ok((decode(row)?, row.get::<_, bool>(4)?)),
        )
        .optional()?;
    if let Some((placed, valid)) = placed {
        ensure!(
            valid && placed.clear(tile).is_some(),
            "invalid furniture at window"
        );
        return Ok(placed);
    }
    let (moved, valid): (bool, bool) = db.query_row(
        "SELECT count(*)>0, count(*)=count(*) FILTER(WHERE origin_object=1)
         FROM cartons WHERE reset_id=?1 AND origin_x=?2 AND origin_y=?3 AND origin_z=?4",
        params![reset, x, y, z],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    ensure!(valid, "invalid furniture origin at window");
    if !moved && blocks_glass(origin).is_some() {
        return Ok(Support::Occupied { origin, version: 0 });
    }
    Ok(Support::Vacant)
}
