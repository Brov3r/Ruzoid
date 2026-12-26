//! Explicit ordinary door controls, revision-checked writes and observer publication.
//!
//! Only chunks with enabled controls retain typed lock entries. A chunk has
//! at most one outstanding proposal so a commit cannot overwrite a different
//! door changed in the same response.

mod mapped;

use super::*;
use anyhow::ensure;
use protocol::{
    objects::DoorReport,
    terrain::{LockState, object_locks},
};

/// Complete, ordered ID 215 state for one changeable chunk.
type Snapshot = Vec<(Object, LockState)>;

/// One generation's exposure to door snapshots and short report guard.
#[derive(Default)]
struct Exposure {
    /// Chunks for which an initial state has been queued.
    chunks: HashSet<[i32; 2]>,
    /// Coalesces unordered reports around one local interaction.
    until: Option<Instant>,
}

/// Sparse activation of fully verified unlocked doors.
#[derive(Default)]
pub(super) struct Controls {
    /// Explicit database rows, including locked doors that must never auto-activate.
    explicit: HashSet<Square>,
    /// Only changed indexed doors occupy memory or persistent rows.
    mapped: HashMap<(Square, i16), mapped::Stored>,
    /// Only explicitly enabled host squares have revisions.
    revisions: HashMap<Square, i64>,
    /// One copy of the merged state per enabled chunk.
    snapshots: HashMap<[i32; 2], Snapshot>,
    /// Knowledge expires on departure and is bounded around the last delivery.
    viewers: HashMap<SessionId, Exposure>,
    /// One proposal per active generation and per affected chunk.
    pending: Vec<Pending>,
}

/// Startup validation and generation-scoped knowledge.
impl Controls {
    /// Checks the explicit controls in `db` against `chunks` in the active `reset`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent, duplicated, locked or obstructed doors. The startup
    /// owner discards partially restored state after any failure.
    pub(super) fn load(
        &mut self,
        db: &Connection,
        reset: i32,
        chunks: &HashMap<[i32; 2], Snapshot>,
    ) -> anyhow::Result<()> {
        self.explicit
            .extend(chunks.values().flatten().filter_map(|(object, state)| {
                matches!(state, LockState::Door { .. }).then_some(object.square)
            }));
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS door_controls(
               reset_id INTEGER NOT NULL,
               x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 32767),
               y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
               object_index INTEGER NOT NULL CHECK(object_index IN (2,3)),
               health INTEGER NOT NULL CHECK(health=500),
               barricaded INTEGER NOT NULL CHECK(barricaded=0),
               obstructed INTEGER NOT NULL CHECK(obstructed=0),
               custom_lock INTEGER NOT NULL CHECK(custom_lock=0),
               revision INTEGER NOT NULL CHECK(revision>=0),
               PRIMARY KEY(reset_id,x,y)
             ) STRICT;",
        )?;
        let mut query = db.prepare(
            "SELECT x,y,object_index,health,barricaded,obstructed,custom_lock,revision
             FROM door_controls WHERE reset_id=?1",
        )?;
        let mut rows = query.query([reset])?;
        while let Some(row) = rows.next()? {
            let square = Square {
                x: row.get(0)?,
                y: row.get(1)?,
                z: 0,
            };
            let object = Object {
                square,
                index: row.get(2)?,
            };
            let revision: i64 = row.get(7)?;
            let key = chunk(square);
            let states = chunks.get(&key).ok_or(Error::Index)?;
            ensure!(
                world::geometry::door_neighbor([square.x, square.y, 0], object.index).is_some()
                    && row.get::<_, i32>(3)? == 500
                    && row.get::<_, i32>(4)? == 0
                    && row.get::<_, i32>(5)? == 0
                    && row.get::<_, i32>(6)? == 0
                    && revision >= 0
                    && states.iter().any(|(at, state)| {
                        *at == object
                            && matches!(
                                state,
                                LockState::Door {
                                    locked: false,
                                    locked_by_key: false,
                                    ..
                                }
                            )
                    })
                    && self.revisions.insert(square, revision).is_none(),
                "invalid saved door control at {object:?}"
            );
            self.snapshots.entry(key).or_insert_with(|| states.clone());
        }
        Ok(())
    }

    /// Records a snapshot sent to `session` for `key` within the current `center` view.
    pub(super) fn introduce(&mut self, session: SessionId, key: [i32; 2], center: [i32; 2]) {
        if self.snapshots.contains_key(&key) {
            let view = self.viewers.entry(session).or_default();
            if view.chunks.len() >= 225 {
                view.chunks
                    .retain(|[x, y]| (x - center[0]).abs() <= 7 && (y - center[1]).abs() <= 7);
            }
            view.chunks.insert(key);
        }
    }

    /// Drops `session` knowledge and cancels unsubmitted decisions through `events`.
    pub(super) fn depart(&mut self, session: SessionId, events: &EventManager) {
        self.viewers.remove(&session);
        self.pending.retain(|p| {
            if p.event.session == session && p.result.is_none() {
                events.emit(Outcome::Cancelled(p.event));
                return false;
            }
            true
        });
    }
}

/// A checked transition relative to an immutable door revision.
#[derive(Clone, Copy)]
struct Change {
    /// Verified host and object index.
    object: Object,
    /// New state, always the opposite of the committed state.
    open: bool,
    /// Explicit saved key identity, absent for indexed door changes.
    key: Option<i32>,
    /// Previous revision protected by the database transaction.
    revision: i64,
    /// Authenticated primary character.
    player: PlayerId,
    /// Server-assigned identity for observer updates.
    id: OnlineId,
}

/// Physical access and saved-state preconditions.
impl Change {
    /// Verifies the active `session` in `hub` against the immutable proposal.
    fn authorized(self, hub: &Hub, session: SessionId) -> bool {
        let Some(actor) = hub.members.get(&session) else {
            return false;
        };
        let Square { x, y, z } = self.object.square;
        if self.key.is_none() {
            return actor.id == self.id
                && actor.changes.is_some()
                && actor
                    .inventory
                    .as_ref()
                    .is_some_and(|(player, _)| *player == self.player)
                && !hub.windows.timed(session)
                && !hub.riding(session)
                && (z != 0
                    || (hub.vehicles.door_clear([x, y], self.player) && hub.car_clear([x, y])))
                && self.map_access(actor, &hub.windows.doors);
        }
        let host = [x, y, i32::from(z)];
        let Some(other) = world::geometry::door_neighbor(host, self.object.index) else {
            return false;
        };
        let standing = |[x, y, _]: [i32; 3]| {
            let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                return false;
            };
            actor.position.map(f32::floor) == [f32::from(x), f32::from(y), 0.0]
        };
        let doors = &hub.windows.doors;
        actor.id == self.id
            && actor.changes.is_some()
            && actor
                .inventory
                .as_ref()
                .is_some_and(|(player, _)| *player == self.player)
            && !hub.windows.timed(session)
            && (standing(host) || standing(other))
            && hub.vehicles.door_clear([x, y], self.player)
            && hub.car_clear([x, y])
            && !hub.riding(session)
            && doors.revisions.get(&self.object.square) == Some(&self.revision)
            && doors
                .viewers
                .get(&session)
                .is_some_and(|v| v.chunks.contains(&chunk(self.object.square)))
    }
}

/// Blocking worker input for one ordinary door transition.
pub(in crate::udp) struct Job {
    /// Active world reset.
    reset: i32,
    /// Trusted compare-and-set values.
    change: Change,
    /// Single result for the world owner.
    reply: oneshot::Sender<bool>,
}

/// Atomic updates to the state and its enabling revision.
impl Job {
    /// Applies this change to `db` only if all trusted inputs still match.
    ///
    /// # Errors
    ///
    /// A missing character, stale world, changed state or SQL failure aborts both updates.
    fn save(&self, db: &mut Connection) -> anyhow::Result<()> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (seed, created): (i64, u32) = tx.query_row(
            "SELECT seed,created_at FROM world_state WHERE id=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        ensure!(
            world::World::new(seed.cast_unsigned(), created).reset_id == self.reset,
            "door reset changed"
        );
        if self.change.key.is_none() {
            self.change.save_map(&tx, self.reset)?;
            tx.commit()?;
            return Ok(());
        }
        let Change {
            object,
            open,
            key,
            revision,
            player,
            ..
        } = self.change;
        let Square { x, y, .. } = object.square;
        let count = tx.execute(
            "UPDATE door_states SET open=?5
             WHERE reset_id=?1 AND x=?2 AND y=?3 AND object_index=?4 AND open=?6
             AND locked=0 AND locked_by_key=0 AND key_id=?7
             AND EXISTS(SELECT 1 FROM characters WHERE player_id=?8 AND reset_id=?1 AND slot=0)",
            params![self.reset, x, y, object.index, open, !open, key, player.0],
        )?;
        ensure!(count == 1, "door state or owner changed");
        let count = tx.execute(
            "UPDATE door_controls SET revision=revision+1
             WHERE reset_id=?1 AND x=?2 AND y=?3 AND object_index=?4 AND revision=?5
             AND health=500 AND barricaded=0 AND obstructed=0 AND custom_lock=0",
            params![self.reset, x, y, object.index, revision],
        )?;
        ensure!(count == 1, "door control changed");
        tx.commit()?;
        Ok(())
    }

    /// Runs one write on the SQLite `db` worker and notifies the tick once.
    pub(in crate::udp) fn run(self, db: &mut Connection) {
        let result = self.save(db);
        if let Err(error) = &result {
            tracing::error!(player_id=self.change.player.0, reset_id=self.reset, door=?self.change.object, %error, "door transition failed");
        }
        if self.reply.send(result.is_ok()).is_err() {
            tracing::error!(player_id=self.change.player.0, door=?self.change.object, "door change owner stopped");
        }
    }
}

/// Reserved transition with prevalidated messages, invisible until commit.
struct Pending {
    /// Immutable event retained for the outcome.
    event: Event,
    /// Worker input and the identity expected before submission.
    change: Change,
    /// Merged explicit states or absence for a single anonymous door projection.
    states: Option<Snapshot>,
    /// Replacement ID 215 response or anonymous ID 197 for replay.
    snapshot: Body,
    /// Actor-specific ID 197 for current observers.
    update: Body,
    /// Present only once the worker owns the transaction.
    result: Option<oneshot::Receiver<bool>>,
}

/// The simulation owner serializes all changes for each enabled chunk.
impl Hub {
    /// Validates a door report in `body` from the admitted `session`.
    ///
    /// # Errors
    ///
    /// Rejects malformed reports, untrusted state, absent authority and
    /// exhausted capacity before dispatching any policy decision.
    pub(in crate::udp::replication::services) fn door_report(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let report = DoorReport::decode(body)?;
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        let object = report.object;
        let square = object.square;
        let key = chunk(square);
        let doors = &self.windows.doors;
        if report.player != Some(actor.id)
            || report.health != 500
            || report.locked
            || report.key_locked
            || report.tried_barricaded
            || report.tried_locked
        {
            return Err(Error::Field);
        }
        let (revision, previous, stored_key, legacy) = if doors.explicit.contains(&square) {
            let revision = *doors.revisions.get(&square).ok_or(Error::Index)?;
            let states = doors.snapshots.get(&key).ok_or(Error::Index)?;
            let Some((
                _,
                LockState::Door {
                    open,
                    locked: false,
                    locked_by_key: false,
                    key_id,
                },
            )) = states.iter().find(|(at, _)| *at == object)
            else {
                return Err(Error::Index);
            };
            (revision, Some(*open), Some(*key_id), Some(states))
        } else {
            let known = doors.mapped.get(&(square, object.index));
            (
                known.map_or(0, |v| v.revision),
                known.map(|v| v.open),
                None,
                None,
            )
        };
        let change = Change {
            object,
            open: report.open,
            key: stored_key,
            revision,
            player: actor.inventory.as_ref().ok_or(Error::Index)?.0,
            id: actor.id,
        };
        if !change.authorized(self, session) || revision == i64::MAX {
            return Err(Error::Index);
        }
        let now = Instant::now();
        if previous == Some(report.open)
            || doors
                .pending
                .iter()
                .any(|p| p.event.session == session || chunk(p.change.object.square) == key)
            || doors
                .viewers
                .get(&session)
                .and_then(|v| v.until)
                .is_some_and(|until| until > now)
        {
            return Ok(());
        }
        if doors.pending.len() >= 64 {
            return Err(Error::Length);
        }
        let (states, snapshot) = if let Some(source) = legacy {
            let mut states = source.clone();
            let Some((_, LockState::Door { open, .. })) =
                states.iter_mut().find(|(at, _)| *at == object)
            else {
                return Err(Error::Index);
            };
            *open = change.open;
            let response = object_locks(key, &states)?.into();
            (Some(states), response)
        } else {
            (
                None,
                DoorReport::map_state(object, change.open, None)?.into(),
            )
        };
        let update = DoorReport::map_state(object, change.open, Some(change.id))?.into();
        let event = Event {
            session,
            action: Action::Door {
                object,
                open: change.open,
            },
        };
        let doors = &mut self.windows.doors;
        let view = doors.viewers.entry(session).or_default();
        view.until = Some(now + Duration::from_millis(250));
        if self.events.permits(event, Edit::None) {
            doors.pending.push(Pending {
                event,
                change,
                states,
                snapshot,
                update,
                result: None,
            });
        } else {
            // A vetoed report has no action number. Require a new snapshot before retry.
            view.chunks.remove(&key);
        }
        Ok(())
    }

    /// Publishes `pending` only when `committed`, including after its actor has departed.
    fn finish_door(&mut self, pending: Pending, committed: bool) {
        let Pending {
            event,
            change,
            states,
            snapshot,
            update,
            ..
        } = pending;
        let square = change.object.square;
        let key = chunk(square);
        let doors = &mut self.windows.doors;
        if !committed {
            if let Some(view) = doors.viewers.get_mut(&event.session) {
                view.chunks.remove(&key);
            }
            self.events.emit(Outcome::Rejected(event));
            return;
        }
        let replay = if let Some(states) = states {
            doors.snapshots.insert(key, states);
            doors.revisions.insert(square, change.revision + 1);
            self.windows.locks.insert(key, snapshot);
            None
        } else {
            Some(self.windows.publish_map_door(
                change.object,
                change.open,
                change.revision + 1,
                snapshot,
            ))
        };
        let current = self
            .members
            .get(&event.session)
            .is_some_and(|actor| actor.id == change.id);
        for (&session, viewer) in &self.members {
            if session == event.session || !in_floor_window(viewer, square) {
                continue;
            }
            if current
                && self.index.visible(session, event.session)
                && viewer.mailbox.tx.capacity() > 0
            {
                viewer.mailbox.send(
                    update.clone(),
                    Mode::Reliable,
                    Some((change.id, event.session)),
                );
            } else if let Some(slot) = replay {
                self.windows.refresh_door(session, key, slot);
            } else {
                self.windows.schedule_request(session, key);
            }
        }
        self.events.emit(Outcome::Applied(event));
    }

    /// Submits checked transactions for `reset` to `jobs` without blocking the tick.
    pub(super) fn settle_doors(&mut self, jobs: &mpsc::Sender<Work>, reset: i32) {
        let mut i = 0;
        while let Some(p) = self.windows.doors.pending.get_mut(i) {
            let committed = if let Some(result) = &mut p.result {
                match result.try_recv() {
                    Ok(value) => value,
                    Err(oneshot::error::TryRecvError::Empty) => {
                        i += 1;
                        continue;
                    }
                    Err(oneshot::error::TryRecvError::Closed) => {
                        tracing::error!(door=?p.change.object, "lost door transaction result");
                        false
                    }
                }
            } else {
                let (change, session) = (p.change, p.event.session);
                if change.authorized(self, session) {
                    match jobs.try_reserve() {
                        Ok(permit) => {
                            let (reply, result) = oneshot::channel();
                            if let Some(pending) = self.windows.doors.pending.get_mut(i) {
                                pending.result = Some(result);
                                permit.send(Work::Door(Job {
                                    reset,
                                    change,
                                    reply,
                                }));
                                i += 1;
                                continue;
                            }
                        }
                        Err(mpsc::error::TrySendError::Full(_)) => {
                            i += 1;
                            continue;
                        }
                        Err(mpsc::error::TrySendError::Closed(_)) => {
                            tracing::error!(door=?change.object, "door change worker unavailable");
                        }
                    }
                }
                false
            };
            let pending = self.windows.doors.pending.swap_remove(i);
            self.finish_door(pending, committed);
        }
    }

    /// Waits for submitted transactions and cancels unsent changes at shutdown.
    pub(super) async fn drain_doors(&mut self) {
        while let Some(mut pending) = self.windows.doors.pending.pop() {
            if let Some(result) = pending.result.take() {
                let committed = result.await.unwrap_or_else(|error| {
                    tracing::error!(%error,door=?pending.change.object,"door shutdown result lost");
                    false
                });
                self.finish_door(pending, committed);
            } else {
                self.events.emit(Outcome::Cancelled(pending.event));
            }
        }
    }
}
