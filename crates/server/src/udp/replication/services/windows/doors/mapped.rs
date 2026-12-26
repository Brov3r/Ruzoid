//! First indoor openings and sparse state replay for indexed ordinary doors.

use super::*;

/// A committed change and the stable position of its anonymous replay message.
#[derive(Clone, Copy)]
pub(super) struct Stored {
    /// Whether the door's open sprite is selected.
    pub(super) open: bool,
    /// Positive database generation. Zero represents absence before first use.
    pub(super) revision: i64,
    /// Index in the append-only playback list of this chunk.
    slot: usize,
}

/// Looks up the exact indexed part, never a neighbor at a similar address.
pub(super) fn site(object: Object) -> Option<world::geometry::SingleDoor> {
    let Square { x, y, z } = object.square;
    world::geometry::single_door([x, y, i32::from(z)], object.index)
        .filter(|site| site.health.is_some())
}

/// Keeps one replay entry per changed door across approaches and client generations.
impl Changes {
    /// Loads the active `reset` from `db` on the startup worker.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent geometry, explicit overrides and invalid or duplicate rows.
    pub(in crate::udp::replication::services::windows) fn restore_map_doors(
        &mut self,
        db: &Connection,
        reset: i32,
    ) -> anyhow::Result<()> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS map_door_changes(
            reset_id INTEGER NOT NULL,
            x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
            y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
            z INTEGER NOT NULL CHECK(z BETWEEN -32 AND 31),
            object_index INTEGER NOT NULL CHECK(object_index BETWEEN 1 AND 127),
            open INTEGER NOT NULL CHECK(open IN (0,1)),
            revision INTEGER NOT NULL CHECK(revision>0),
            PRIMARY KEY(reset_id,x,y,z,object_index)
        ) STRICT;",
        )?;
        let mut query = db.prepare(
            "SELECT x,y,z,object_index,open,revision FROM map_door_changes
            WHERE reset_id=?1 ORDER BY z,y,x,object_index",
        )?;
        let mut rows = query.query([reset])?;
        while let Some(row) = rows.next()? {
            let square = Square {
                x: row.get(0)?,
                y: row.get(1)?,
                z: row.get(2)?,
            };
            let object = Object {
                square,
                index: row.get(3)?,
            };
            let value: u8 = row.get(4)?;
            let revision: i64 = row.get(5)?;
            ensure!(
                value <= 1
                    && revision > 0
                    && !self.doors.explicit.contains_key(&square)
                    && !self.doors.mapped.contains_key(&(square, object.index)),
                "invalid indexed door at {object:?}"
            );
            let Some(health) = site(object).and_then(|door| door.health) else {
                anyhow::bail!("unregistered door at {object:?}");
            };
            let body = DoorReport::leaf_state(object, value == 1, health, None)?.into();
            self.publish_map_door(object, value == 1, revision, body);
        }
        self.restore_groups(db, reset)
    }

    /// Replaces the old replay `body` for `object` with the committed `open` and `revision`.
    ///
    /// Returns its stable replay slot for catch-up after an interrupted introduction.
    pub(super) fn publish_map_door(
        &mut self,
        object: Object,
        open: bool,
        revision: i64,
        body: Body,
    ) -> usize {
        let key = (object.square, object.index);
        let messages = self.chunks.entry(chunk(object.square)).or_default();
        let slot = if let Some(old) = self.doors.mapped.get(&key)
            && let Some(message) = messages.get_mut(old.slot)
        {
            *message = body;
            old.slot
        } else {
            let slot = messages.len();
            messages.push(body);
            slot
        };
        self.doors.mapped.insert(
            key,
            Stored {
                open,
                revision,
                slot,
            },
        );
        slot
    }

    /// Schedules the latest door at `slot` in chunk `key` for an anonymous `session` update.
    ///
    /// When a replay is already in progress, refresh only slots it has passed.
    pub(super) fn refresh_door(&mut self, session: SessionId, key: [i32; 2], slot: usize) {
        let cursor = self
            .cursors
            .entry(session)
            .or_default()
            .entry(key)
            .or_default();
        if slot < cursor.next {
            cursor.updated_doors.insert(slot);
        }
    }
}

/// Checks provenance again on the tick and then inside the SQLite transaction.
impl Change {
    /// Tests `actor` on the exact edge against the currently `known` committed state.
    pub(super) fn map_access(self, actor: &Presence, known: &Controls) -> bool {
        let Some(site) = site(self.object) else {
            return false;
        };
        let door = site.edge;
        let square = self.object.square;
        if known.explicit.contains_key(&square) {
            return false;
        }
        let current = known.mapped.get(&(square, self.object.index));
        if current.map_or(0, |v| v.revision) != self.revision
            || (current.is_none() && self.open == door.initially_open)
        {
            return false;
        }
        let [x, y, z] = actor.position.map(f32::floor);
        let at = |cx, cy| {
            let (Ok(cx), Ok(cy)) = (u16::try_from(cx), u16::try_from(cy)) else {
                return false;
            };
            [x, y, z] == [f32::from(cx), f32::from(cy), f32::from(square.z)]
        };
        (at(square.x, square.y)
            && (current.is_some() || door.initially_open || site.climbable || door.host_room))
            || (at(door.opposite[0], door.opposite[1])
                && (current.is_some()
                    || door.initially_open
                    || site.climbable
                    || door.opposite_room))
    }

    /// Saves the authorized transition in `tx` under `reset` without manufacturing a key ID.
    ///
    /// # Errors
    ///
    /// Rejects a missing actor, a conflicting explicit door, a lost revision or invalid geometry.
    pub(super) fn save_map(self, tx: &rusqlite::Transaction<'_>, reset: i32) -> anyhow::Result<()> {
        let Square { x, y, z } = self.object.square;
        ensure!(site(self.object).is_some(), "unregistered ordinary door");
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM characters WHERE player_id=?1 AND reset_id=?2 AND slot=0)
            AND (?5<>0 OR NOT EXISTS(SELECT 1 FROM door_states WHERE reset_id=?2 AND x=?3 AND y=?4))",
            params![self.player.0,reset,x,y,z],|row|row.get(0))?;
        ensure!(valid, "map door owner or explicit state changed");
        let written = if self.revision == 0 {
            ensure!(
                site(self.object).is_some_and(|site| site.edge.initially_open != self.open),
                "unchanged initial door state"
            );
            tx.execute(
                "INSERT INTO map_door_changes(reset_id,x,y,z,object_index,open,revision)
                VALUES(?1,?2,?3,?4,?5,?6,1)",
                params![reset, x, y, z, self.object.index, self.open],
            )?
        } else {
            tx.execute(
                "UPDATE map_door_changes SET open=?6,revision=revision+1
                WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5
                AND open<>?6 AND revision=?7",
                params![reset, x, y, z, self.object.index, self.open, self.revision],
            )?
        };
        ensure!(written == 1, "indexed door state changed");
        Ok(())
    }
}
