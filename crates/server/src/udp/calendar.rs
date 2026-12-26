//! World time shared by admission, checkpoints and the dry climate cycle.

use anyhow::{Context, ensure};
use rusqlite::{Connection, Transaction};
use std::time::Duration;

/// Active time before startup and the last checkpoint handed to the FIFO.
#[derive(Default)]
pub(super) struct Calendar {
    /// Immutable saved real time with at least one active player.
    epoch: Duration,
    /// Latest total active time accepted into the storage queue.
    pub(super) queued: Duration,
    /// A departure requires a checkpoint even if nobody moved.
    pub(super) departing: bool,
    /// Persistent world key used by the climate generator.
    pub(super) reset: i32,
}

/// Tick-owned calendar snapshots. Only the startup loader touches storage.
impl Calendar {
    /// Loads the active clock for `reset` from `db`, migrating older worlds at zero.
    ///
    /// # Errors
    ///
    /// Rejects another world's clock, malformed storage or an unrepresentable
    /// game date before the socket starts. A failed migration rolls back.
    pub(super) fn load(db: &Connection, reset: i32) -> anyhow::Result<Self> {
        let tx = db.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS world_clock (
                id INTEGER PRIMARY KEY CHECK(id=1) REFERENCES world_state(id),
                reset_id INTEGER NOT NULL,
                elapsed_ms INTEGER NOT NULL CHECK(elapsed_ms>=0)
            ) STRICT;",
        )?;
        tx.execute(
            "INSERT INTO world_clock(id, reset_id, elapsed_ms) VALUES(1, ?1, 0)
             ON CONFLICT(id) DO NOTHING",
            [reset],
        )?;
        let millis = tx
            .query_row(
                "SELECT elapsed_ms FROM world_clock WHERE id=1 AND reset_id=?1",
                [reset],
                |row| row.get::<_, i64>(0),
            )
            .context("invalid active time or different saved world")?;
        let epoch = Duration::from_millis(u64::try_from(millis)?);
        super::entry::clock(epoch, 0, 0).context("saved time exceeds game calendar")?;
        tx.commit()?;
        Ok(Self {
            epoch,
            queued: epoch,
            departing: false,
            reset,
        })
    }

    /// Adds the current process's active `session` duration to the saved epoch.
    pub(super) fn elapsed(&self, session: Duration) -> Duration {
        self.epoch.saturating_add(session)
    }

    /// Requests a clock-only checkpoint at `elapsed` on departure or every 30 active seconds.
    pub(super) fn due(&self, elapsed: Duration) -> bool {
        elapsed > self.queued
            && (self.departing || elapsed.saturating_sub(self.queued) >= Duration::from_secs(30))
    }
}

/// Checkpoints total real `elapsed` time for `reset` alongside player positions in `tx`.
///
/// # Errors
///
/// Rejects a missing row, a regressing clock, the wrong world and storage errors.
/// The caller owns commit and rollback.
pub(super) fn save(tx: &Transaction<'_>, reset: i32, elapsed: Duration) -> anyhow::Result<()> {
    let millis = i64::try_from(elapsed.as_millis())?;
    ensure!(
        tx.execute(
            "UPDATE world_clock SET elapsed_ms=?1
             WHERE id=1 AND reset_id=?2 AND elapsed_ms<=?1",
            (millis, reset),
        )? == 1,
        "clock checkpoint outside the active world timeline"
    );
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/udp/calendar.rs"]
mod tests;
