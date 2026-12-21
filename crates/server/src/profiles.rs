//! Durable primary characters owned by authenticated accounts, scoped to a world.
use crate::accounts::PlayerId;
use anyhow::{Context, ensure};
use protocol::{character, login::PlayerSlot, profile::Reply};
use rusqlite::{Connection, OptionalExtension, params};
use tokio::sync::oneshot;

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
        "SELECT player_id, reset_id, slot, version, x, y, z, character FROM characters LIMIT 0",
    )?;
    Ok(())
}

/// A new primary player, already validated and serialized by the server.
pub(crate) struct NewPlayer {
    /// Server-selected tile center and floor.
    pub(crate) position: [f32; 3],
    /// Version-253 record generated from the editor submission.
    pub(crate) bytes: Vec<u8>,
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
    /// Rejects inconsistent records, duplicate creation and failed statements.
    /// A failed insert leaves the original profile untouched.
    fn execute(&self, db: &Connection) -> anyhow::Result<Answer> {
        let id = self.player.0;
        if let Some(new) = &self.create {
            let [x, y, z] = new.position;
            let response = character::created(&new.bytes)?;
            db.execute(
                "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
                VALUES(?1,?2,0,253,?3,?4,?5,?6)",
                params![id, self.reset_id, x, y, z, new.bytes],
            )?;
            tracing::info!(player_id = id, slot = 0, "character saved");
            return Ok(Answer::Created(response));
        }
        let mut stmt = db.prepare_cached(
            "SELECT c.x,c.y,c.z,c.version,length(c.character),
            CASE WHEN length(c.character) BETWEEN 1 AND 32768 THEN c.character END,
            CASE WHEN length(CAST(p.username AS BLOB)) BETWEEN 1 AND 128 THEN p.username END
            FROM characters c JOIN players p ON p.id=c.player_id
            WHERE c.player_id=?1 AND c.reset_id=?2 AND c.slot=0",
        )?;
        let row = stmt
            .query_row(params![id, self.reset_id], |r| {
                Ok((
                    [r.get::<_, f32>(0)?, r.get(1)?, r.get(2)?],
                    r.get::<_, i32>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, Vec<u8>>(5)?,
                    r.get::<_, String>(6)?,
                ))
            })
            .optional()?;
        let (packet, present) = match row {
            None => (Reply::Absent(PlayerSlot(0)).encode()?, false),
            Some((position, version, size, bytes, name)) => {
                ensure!(
                    version == 253 && usize::try_from(size)? == bytes.len(),
                    "incompatible saved character"
                );
                let stored = bytes.get(10..22).context("incomplete player position")?;
                for (raw, value) in stored.as_chunks::<4>().0.iter().zip(position) {
                    ensure!(*raw == value.to_be_bytes(), "saved position mismatch");
                }
                (
                    Reply::Present {
                        position,
                        name: &name,
                        character: &bytes,
                    }
                    .encode()?,
                    true,
                )
            }
        };
        Ok(Answer::Profile { packet, present })
    }
}

#[cfg(test)]
#[path = "../tests/unit/profiles.rs"]
mod tests;
