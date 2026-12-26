//! Timed interactions with verified intact panes and host-side curtains.
//!
//! The window Done starts the client's animation. A matching subsequent
//! report confirms the transition. A curtain is toggled by the worker
//! before sending Done, so no client state report is accepted for it.

use super::*;
use crate::udp::replication::items::fresh;
use anyhow::ensure;
use protocol::{
    equipment::{ObjectActionKind, Source},
    objects::{WindowReport, floor_curtain_state as curtain_state},
};

/// Resolves a managed pane and its optional curtain at `host` and `index`.
///
/// Additional decorations may follow an independently verified indoor
/// window. No object following such a pane is inferred to be a curtain.
fn binding(host: [i32; 3], index: i16) -> Option<(world::geometry::Pane, Option<i16>)> {
    if let Some(level) = world::geometry::floor_window(host, index) {
        return level.operable.then_some((level.sides, level.curtain));
    }
    world::geometry::opening(host, index).or_else(|| {
        world::geometry::indoor_opening(host, index)?;
        Some((world::geometry::pane(host, index)?, None))
    })
}

/// Revision-checked state of one pane and its optional curtain.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct State {
    /// Index of the window itself.
    index: i16,
    /// Last committed aperture.
    open: bool,
    /// Once damaged the pane is replayed only through the durable impact path.
    broken: bool,
    /// Last committed curtain state, absent on a bare pane.
    curtain: Option<bool>,
    /// Compare-and-set value shared by the two objects.
    revision: i64,
    /// Initial position of the window in its chunk projection.
    slot: u8,
}

/// Maximum simultaneous pane and curtain projections per chunk.
/// All supported signed-floor addresses fit the existing playback mask.
const SLOTS: usize = 128;

/// Marks the checked `object` broken in the caller's impact transaction `tx`.
///
/// The previous `control` must still belong to `reset`. A previously
/// unmanaged pane must still have no controls.
///
/// # Errors
///
/// A stale revision, moved curtain, new lock, different object or failed
/// SQL statement aborts the caller's transaction.
pub(super) fn retire(
    tx: &rusqlite::Transaction<'_>,
    reset: i32,
    object: Object,
    control: Option<State>,
) -> anyhow::Result<()> {
    let Square { x, y, z } = object.square;
    if levels::resolve(object).is_some() {
        levels::unclaimed(tx, reset, object.square)?;
        if let Some(state) = control {
            let changed = tx.execute(
                "UPDATE level_window_controls SET health=0,revision=revision+1
                 WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5
                 AND open=0 AND health=50 AND revision=?6 AND curtain_open IS ?7",
                params![reset, x, y, z, object.index, state.revision, state.curtain],
            )?;
            ensure!(changed == 1, "level pane changed before impact");
        } else {
            let present:bool=tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM level_window_controls WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5)",
                params![reset,x,y,z,object.index],|row|row.get(0))?;
            ensure!(!present, "level window controls changed before impact");
        }
        return Ok(());
    }
    if let Some(state) = control {
        let changed = tx.execute(
            "UPDATE window_controls SET health=0,revision=revision+1
             WHERE reset_id=?1 AND x=?2 AND y=?3 AND object_index=?4
             AND open=0 AND health=50 AND revision=?5 AND curtain_open IS ?6
             AND locked=0 AND perma_locked=0 AND barricaded=0 AND alarmed=0
             AND curtain_locked=0 AND curtain_barricaded=0",
            params![reset, x, y, object.index, state.revision, state.curtain],
        )?;
        ensure!(changed == 1, "window changed before impact");
    } else {
        let present: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM window_controls WHERE reset_id=?1 AND x=?2 AND y=?3)",
            params![reset, x, y],
            |row| row.get(0),
        )?;
        ensure!(!present, "window controls changed before impact");
    }
    Ok(())
}

/// Sparse controls and bounded work for the current reset.
#[derive(Default)]
pub(super) struct Openings {
    /// States restored at startup or committed following an indoor opening.
    states: HashMap<Square, State>,
    /// Each signed-floor square contributes at most two envelopes.
    chunks: HashMap<[i32; 2], Vec<Option<Body>>>,
    /// One reservation per actor and per host.
    pending: Vec<Pending>,
}

/// Load-time validation, paced projection and cancellation.
impl Openings {
    /// Tests the committed aperture of this exact `square` and pane `index`.
    pub(super) fn is_open(&self, square: Square, index: i16) -> bool {
        self.states
            .get(&square)
            .is_some_and(|state| state.index == index && state.open)
    }

    /// Restores controls from `db` for `reset`, matching each `broken` pane by index.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent locks, health, obstructions, object addresses
    /// and revisions. Any partially loaded state is discarded by startup.
    pub(super) fn load(
        &mut self,
        db: &Connection,
        reset: i32,
        broken: &HashSet<(Square, i16)>,
    ) -> anyhow::Result<()> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS window_controls(
              reset_id INTEGER NOT NULL,
              x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
              y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
              object_index INTEGER NOT NULL CHECK(object_index IN (2,3)),
              open INTEGER NOT NULL CHECK(open IN (0,1)),
              health INTEGER NOT NULL CHECK(health IN (0,50)),
              locked INTEGER NOT NULL CHECK(locked=0),
              perma_locked INTEGER NOT NULL CHECK(perma_locked=0),
              barricaded INTEGER NOT NULL CHECK(barricaded=0),
              alarmed INTEGER NOT NULL CHECK(alarmed=0),
              curtain_open INTEGER CHECK(curtain_open IN (0,1)),
              curtain_locked INTEGER NOT NULL CHECK(curtain_locked=0),
              curtain_barricaded INTEGER NOT NULL CHECK(curtain_barricaded=0),
              revision INTEGER NOT NULL CHECK(revision>=0),
              CHECK(health=50 OR open=0),
              PRIMARY KEY(reset_id,x,y)
             ) STRICT;",
        )?;
        let mut query = db.prepare(
            "SELECT x,y,object_index,open,curtain_open,revision,
              locked=0 AND perma_locked=0 AND barricaded=0
              AND alarmed=0 AND curtain_locked=0 AND curtain_barricaded=0,health,0 AS z,0
             FROM window_controls WHERE reset_id=?1
             UNION ALL
             SELECT x,y,object_index,open,curtain_open,revision,revision>=1,health,z,1
             FROM level_window_controls WHERE reset_id=?1 ORDER BY z,y,x",
        )?;
        let mut rows = query.query([reset])?;
        while let Some(row) = rows.next()? {
            let square = Square {
                x: row.get(0)?,
                y: row.get(1)?,
                z: row.get(8)?,
            };
            let index = row.get(2)?;
            let open: u8 = row.get(3)?;
            let curtain: Option<u8> = row.get(4)?;
            let revision: i64 = row.get(5)?;
            let health: i32 = row.get(7)?;
            let destroyed = broken.contains(&(square, index));
            let host = [square.x, square.y, i32::from(square.z)];
            let (_, attached) = binding(host, index).ok_or(Error::Index)?;
            ensure!(
                levels::resolve(Object { square, index }).is_some() == row.get::<_, bool>(9)?
                    && open <= 1
                    && curtain.is_none_or(|v| v <= 1)
                    && curtain.is_some() == attached.is_some()
                    && revision >= 0
                    && row.get::<_, bool>(6)?
                    && if destroyed {
                        open == 0 && health == 0
                    } else {
                        health == 50
                    }
                    && !self.states.contains_key(&square),
                "inconsistent intact window control at {square:?}"
            );
            let entries = self.chunks.entry(chunk(square)).or_default();
            ensure!(
                entries.len() + 1 + usize::from(attached.is_some()) <= SLOTS,
                "oversized window projection"
            );
            let state = State {
                index,
                open: open == 1,
                broken: destroyed,
                curtain: curtain.map(|n| n == 1),
                revision,
                slot: u8::try_from(entries.len())?,
            };
            entries.push(if state.broken {
                None
            } else {
                Some(
                    WindowReport {
                        object: Object { square, index },
                        open: state.open,
                    }
                    .encode_world()?
                    .into(),
                )
            });
            if let Some((index, open)) = attached.zip(state.curtain) {
                entries.push(Some(curtain_state(Object { square, index }, open)?.into()));
            }
            self.states.insert(square, state);
        }
        Ok(())
    }

    /// Reports whether any ID 197 state can be replayed.
    pub(super) fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    /// Returns the controlled state for `object`, or absence for an ordinary strike.
    ///
    /// # Errors
    ///
    /// Rejects competing reservations and open, destroyed or mismatched panes.
    pub(super) fn strike(
        &self,
        object: Object,
        session: SessionId,
    ) -> Result<Option<State>, Error> {
        let state = self
            .states
            .get(&object.square)
            .copied()
            .filter(|s| s.index == object.index);
        if self
            .pending
            .iter()
            .any(|p| p.event.session == session || p.transition.object.square == object.square)
            || state.is_some_and(|s| s.open || s.broken || s.revision == i64::MAX)
        {
            return Err(Error::Field);
        }
        Ok(state)
    }

    /// Retires only the projection for the committed `object`, preserving a neighbor.
    pub(super) fn smashed(&mut self, object: Object) {
        let square = object.square;
        if let Some(state) = self
            .states
            .get_mut(&square)
            .filter(|s| s.index == object.index)
        {
            state.broken = true;
            state.revision += 1;
            if let Some(slot) = self
                .chunks
                .get_mut(&chunk(square))
                .and_then(|v| v.get_mut(usize::from(state.slot)))
            {
                *slot = None;
            } else {
                tracing::error!(?square, "missing retired pane projection");
            }
        }
    }

    /// Checks for a timed pane operation on `square` that conflicts with climbing.
    pub(super) fn reserved(&self, square: Square) -> bool {
        self.pending
            .iter()
            .any(|p| p.transition.object.square == square)
    }

    /// Indicates whether `session` owns an exclusive timed action.
    pub(super) fn busy(&self, session: SessionId) -> bool {
        self.pending.iter().any(|p| p.event.session == session)
    }

    /// Returns a bit per state in the requested `key`, zero for an unknown chunk.
    pub(super) fn mask(&self, key: [i32; 2]) -> u128 {
        self.chunks.get(&key).map_or(0, |entries| {
            if entries.len() == SLOTS {
                u128::MAX
            } else {
                (1_u128 << entries.len()) - 1
            }
        })
    }

    /// Sends pending `bits` for `key` to `actor` within the shared `budget`.
    pub(super) fn deliver(
        &self,
        key: [i32; 2],
        bits: &mut u128,
        actor: &Presence,
        budget: &mut usize,
    ) {
        while *bits != 0 && *budget > 0 {
            let slot = bits.trailing_zeros();
            *bits &= *bits - 1;
            if let Some(entry) = usize::try_from(slot)
                .ok()
                .and_then(|i| self.chunks.get(&key)?.get(i))
            {
                if let Some(body) = entry {
                    actor.mailbox.send(body.clone(), Mode::Reliable, None);
                    *budget -= 1;
                }
            } else {
                tracing::error!(?key, slot, "invalid window projection cursor");
            }
        }
    }

    /// Cancels unsubmitted work for `session` and optional `reference` through `events`.
    pub(super) fn cancel(
        &mut self,
        session: SessionId,
        reference: Option<ActionId>,
        events: &EventManager,
    ) {
        if let Some(i) = self.pending.iter().position(|p| {
            p.event.session == session
                && reference.is_none_or(|id| id == p.reference)
                && p.result.is_none()
        }) {
            let pending = self.pending.swap_remove(i);
            events.emit(Outcome::Cancelled(pending.event));
        }
    }
}

/// One checked before-and-after transition for a single host.
#[derive(Clone, Copy)]
struct Transition {
    /// Exact actor account.
    player: PlayerId,
    /// Exact actor identity at authorization.
    id: OnlineId,
    /// Pane or directly attached curtain.
    object: Object,
    /// A first indoor opening requires continued absence of any saved state.
    initial: bool,
    /// Saved state and projection slot at authorization.
    before: State,
    /// Proposed state with incremented revision.
    after: State,
}

/// Shared authority checks before dispatch and on the way to the worker.
impl Transition {
    /// Checks the current `actor` and `controls` against the immutable reservation.
    fn authorized(self, actor: &Presence, controls: &HashMap<Square, State>) -> bool {
        let square = self.object.square;
        let [x, y, z] = [square.x, square.y, i32::from(square.z)];
        let host = [x, y, z];
        let pane = if self.initial {
            if controls.contains_key(&square) {
                return false;
            }
            world::geometry::indoor_opening(host, self.before.index)
                .or_else(|| world::geometry::floor_window(host, self.before.index)?.indoor)
        } else {
            if controls.get(&square) != Some(&self.before) {
                return false;
            }
            binding(host, self.before.index).map(|(pane, _)| pane)
        };
        let Some(pane) = pane else {
            return false;
        };
        let on = |[x, y, _]: [i32; 3]| {
            let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                return false;
            };
            actor.position.map(f32::floor) == [f32::from(x), f32::from(y), f32::from(square.z)]
        };
        actor.changes.is_some()
            && self.id == actor.id
            && actor
                .inventory
                .as_ref()
                .is_some_and(|(id, _)| *id == self.player)
            && ((pane.host_clear && on([x, y, z]))
                || (self.object.index == self.before.index
                    && pane.opposite_clear
                    && on(pane.opposite)))
    }
}

/// Reservation held until the animation, worker result or a documented cancellation.
struct Pending {
    /// Immutable policy identity.
    event: Event,
    /// Validated timed reference.
    reference: ActionId,
    /// Expected state, actor and target.
    transition: Transition,
    /// Earliest animation grant, then the report timeout.
    deadline: Instant,
    /// Private completion, taken when releasing a window animation.
    done: Option<Body>,
    /// True for a curtain or after a matching client animation report.
    confirmed: bool,
    /// Prevalidated ID 197 update for the changed object.
    projection: Body,
    /// Initial verified curtain position for future snapshot requests.
    initial_curtain: Option<Body>,
    /// Only present after the transaction enters the worker.
    result: Option<oneshot::Receiver<bool>>,
}

/// Blocking worker input for one verified transition.
pub(in crate::udp) struct Job {
    /// Active reset.
    reset: i32,
    /// Checked actor and states.
    transition: Transition,
    /// Transaction outcome for the simulation owner.
    reply: oneshot::Sender<bool>,
}

/// Compares the complete enabled state before changing either opening.
impl Job {
    /// Writes the new position and revision atomically to `db`.
    ///
    /// # Errors
    ///
    /// A stale world, actor, lock, position or revision aborts the transaction.
    fn save(&self, db: &mut Connection) -> anyhow::Result<()> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (seed, created): (i64, u32) = tx.query_row(
            "SELECT seed,created_at FROM world_state WHERE id=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        ensure!(
            world::World::new(seed.cast_unsigned(), created).reset_id == self.reset,
            "window reset changed"
        );
        let Transition {
            object,
            player,
            before,
            after,
            ..
        } = self.transition;
        let Square { x, y, z } = object.square;
        if levels::resolve(Object {
            square: object.square,
            index: before.index,
        })
        .is_some()
        {
            levels::unclaimed(&tx, self.reset, object.square)?;
            let current:bool=tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM characters WHERE player_id=?1 AND reset_id=?2 AND slot=0)
                 AND EXISTS(SELECT 1 FROM level_window_impacts WHERE reset_id=?2 AND x=?3 AND y=?4 AND z=?5 AND object_index=?7
                 UNION ALL SELECT 1 FROM level_corner_impacts WHERE reset_id=?2 AND x=?3 AND y=?4 AND z=?5 AND object_index=?7)=?6",
                params![player.0,self.reset,x,y,z,before.broken,before.index], |row|row.get(0))?;
            ensure!(current, "level window impact or owner changed");
            let changed = if self.transition.initial {
                tx.execute(
                    "INSERT INTO level_window_controls(reset_id,x,y,z,object_index,open,health,curtain_open,revision)
                     VALUES(?1,?2,?3,?4,?5,1,50,?6,1)",
                    params![self.reset,x,y,z,before.index,before.curtain])?
            } else {
                tx.execute(
                    "UPDATE level_window_controls SET open=?6,curtain_open=?7,revision=revision+1
                     WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5
                     AND open=?8 AND curtain_open IS ?9 AND revision=?10 AND health=?11",
                    params![
                        self.reset,
                        x,
                        y,
                        z,
                        before.index,
                        after.open,
                        after.curtain,
                        before.open,
                        before.curtain,
                        before.revision,
                        if before.broken { 0 } else { 50 }
                    ],
                )?
            };
            ensure!(changed == 1, "level window changed");
            tx.commit()?;
            return Ok(());
        }
        if self.transition.initial {
            // Only the matching success report established an unlocked
            // pane. Never publish an intermediate state or replace a row.
            let inserted = tx.execute(
                "INSERT INTO window_controls(reset_id,x,y,object_index,open,health,locked,
                 perma_locked,barricaded,alarmed,curtain_open,curtain_locked,curtain_barricaded,revision)
                 SELECT ?1,?2,?3,?4,0,50,0,0,0,0,?5,0,0,0
                 WHERE NOT EXISTS(SELECT 1 FROM window_locks WHERE reset_id=?1 AND x=?2 AND y=?3)",
                params![self.reset, x, y, before.index, before.curtain],
            )?;
            ensure!(inserted == 1, "window lock changed before first opening");
        }
        let n = tx.execute(
            "UPDATE window_controls SET open=?5,curtain_open=?6,revision=revision+1
             WHERE reset_id=?1 AND x=?2 AND y=?3 AND object_index=?4
             AND open=?7 AND curtain_open IS ?8 AND revision=?9 AND health=?11
             AND locked=0 AND perma_locked=0 AND barricaded=0 AND alarmed=0
             AND curtain_locked=0 AND curtain_barricaded=0
             AND EXISTS(SELECT 1 FROM characters WHERE player_id=?10 AND reset_id=?1 AND slot=0)
             AND EXISTS(SELECT 1 FROM smashed_windows WHERE reset_id=?1 AND x=?2 AND y=?3
             UNION ALL SELECT 1 FROM smashed_windows_over_beds WHERE reset_id=?1 AND x=?2 AND y=?3
             UNION ALL SELECT 1 FROM window_impacts WHERE reset_id=?1 AND x=?2 AND y=?3
             UNION ALL SELECT 1 FROM shopfront_impacts WHERE reset_id=?1 AND x=?2 AND y=?3)=?12",
            params![
                self.reset,
                x,
                y,
                before.index,
                after.open,
                after.curtain,
                before.open,
                before.curtain,
                before.revision,
                player.0,
                if before.broken { 0 } else { 50 },
                before.broken
            ],
        )?;
        ensure!(n == 1, "window state or owner changed");
        tx.commit()?;
        Ok(())
    }

    /// Writes on the dedicated `db` owner and sends a single result.
    pub(in crate::udp) fn run(self, db: &mut Connection) {
        let result = self.save(db);
        if let Err(error) = &result {
            tracing::error!(player_id=self.transition.player.0,reset_id=self.reset,object=?self.transition.object,%error,"window transition failed");
        }
        if self.reply.send(result.is_ok()).is_err() {
            tracing::error!(object=?self.transition.object,"window transition owner stopped");
        }
    }
}

/// Advances the timed action without holding any world borrow across a worker call.
impl Pending {
    /// Returns a terminal result or waits for the next tick.
    ///
    /// Rechecks the current `actor` and `states` until submission to `jobs`
    /// for `reset`. The client report deadline uses monotonic `now`.
    fn advance(
        &mut self,
        actor: Option<&mut Presence>,
        states: &HashMap<Square, State>,
        jobs: &mpsc::Sender<Work>,
        reset: i32,
        now: Instant,
    ) -> Option<bool> {
        if let Some(result) = &mut self.result {
            return match result.try_recv() {
                Ok(value) => Some(value),
                Err(oneshot::error::TryRecvError::Empty) => None,
                Err(oneshot::error::TryRecvError::Closed) => {
                    tracing::error!(object=?self.transition.object,"lost window transition result");
                    Some(false)
                }
            };
        }
        let Some(actor) = actor.filter(|a| self.transition.authorized(a, states)) else {
            return Some(false);
        };
        if !self.confirmed {
            if now < self.deadline {
                return None;
            }
            let Some(done) = self.done.take() else {
                return Some(false);
            };
            if !actor.mailbox.inventory(done, 1) {
                actor.changes = None;
                return Some(false);
            }
            // Done grants the client animation. Only its resulting ID 197
            // can release a window transition to the worker.
            self.deadline = now + Duration::from_secs(5);
            return None;
        }
        match jobs.try_reserve() {
            Ok(permit) => {
                let (reply, result) = oneshot::channel();
                self.result = Some(result);
                permit.send(Work::Opening(Job {
                    reset,
                    transition: self.transition,
                    reply,
                }));
                None
            }
            Err(mpsc::error::TrySendError::Full(_)) => None,
            Err(mpsc::error::TrySendError::Closed(_)) => {
                tracing::error!(object=?self.transition.object,"window transition worker unavailable");
                Some(false)
            }
        }
    }
}

/// Reserves and projects the two timed controls on the simulation owner.
impl Hub {
    /// Validates a timed `body` against explicit controls for `session`.
    ///
    /// # Errors
    ///
    /// Rejects malformed, unsupported, stale, distant or conflicting requests.
    /// The caller retains the existing fallback for unsupported timed actions.
    pub(in crate::udp::replication) fn open_control(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        if self.riding(session) {
            return Err(Error::Field);
        }
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        let packet = Packet::decode(body, Source::Client).map_err(|_| Error::Field)?;
        let request = packet
            .object_action(actor.id)
            .map_err(|_| Error::Field)?
            .ok_or(Error::Message)?;
        let reference = request.action;
        let [x, y, z] = request.square;
        let square = Square {
            x,
            y,
            z: i8::try_from(z).map_err(|_| Error::Field)?,
        };
        let object = Object {
            square,
            index: request.index,
        };
        if request.kind == ObjectActionKind::Window
            && (self.windows.edits.boarded(object) || self.items.building_at(square))
        {
            if !fresh(actor, reference, false) {
                return Err(Error::Field);
            }
            actor.completed[0] = Some(reference);
            return Self::refuse(actor, reference, false);
        }
        let controls = &mut self.windows.openings;
        let saved = controls.states.get(&square).copied();
        let initial = saved.is_none();
        if !fresh(actor, reference, false)
            || self
                .windows
                .pending
                .iter()
                .any(|p| p.pair.window.square == square || p.event.session == session)
            || controls.pending.len() >= 128
            || controls
                .pending
                .iter()
                .any(|p| {
                    p.event.session == session
                        || p.transition.object.square == square
                        // Keep the new projection slot stable until the transaction settles.
                        || (initial && p.transition.initial && chunk(p.transition.object.square) == chunk(square))
                })
        {
            return Err(Error::Field);
        }
        let mut initial_curtain = None;
        let before = if let Some(state) = saved {
            state
        } else {
            if request.kind != ObjectActionKind::Window
                || self.windows.broken.contains(&(square, object.index))
            {
                return Err(Error::Index);
            }
            let (_, attached) = binding(request.square, object.index).ok_or(Error::Index)?;
            let slot = controls.chunks.get(&chunk(square)).map_or(0, Vec::len);
            if slot + 1 + usize::from(attached.is_some()) > SLOTS {
                return Err(Error::Length);
            }
            if let Some(index) = attached {
                initial_curtain = Some(curtain_state(Object { square, index }, true)?.into());
            }
            State {
                index: object.index,
                open: false,
                broken: false,
                curtain: attached.map(|_| true),
                revision: 0,
                slot: u8::try_from(slot).map_err(|_| Error::Length)?,
            }
        };
        let mut after = before;
        after.revision = before.revision.checked_add(1).ok_or(Error::Length)?;
        let (action, duration, projection) = match request.kind {
            ObjectActionKind::Window if object.index == before.index && !before.broken => {
                after.open = !before.open;
                let open = after.open;
                (
                    Action::WindowToggle {
                        reference,
                        object,
                        open,
                    },
                    20,
                    WindowReport { object, open }.encode_world()?,
                )
            }
            ObjectActionKind::Curtain if object.index == before.index + 1 => {
                let open = !before.curtain.ok_or(Error::Index)?;
                after.curtain = Some(open);
                (
                    Action::Curtain {
                        reference,
                        object,
                        open,
                    },
                    0,
                    curtain_state(object, open)?,
                )
            }
            _ => return Err(Error::Index),
        };
        let transition = Transition {
            player: actor.inventory.as_ref().ok_or(Error::Index)?.0,
            id: actor.id,
            object,
            initial,
            before,
            after,
        };
        if !transition.authorized(actor, &controls.states) || actor.mailbox.tx.capacity() < 2 {
            return Err(Error::Field);
        }
        let reply = |duration| {
            Packet::TimedResult {
                action: reference,
                player: actor.id,
                duration,
            }
            .encode()
            .map(Body::from)
            .map_err(|_| Error::Field)
        };
        let accept = reply(Some(duration))?;
        let done = reply(None)?;
        let time = Duration::from_millis(u64::try_from(duration).map_err(|_| Error::Field)?);
        let event = Event { session, action };
        let permitted = self.events.permits(event, Edit::None);
        actor.completed[0] = Some(reference);
        if !permitted {
            return Self::refuse(actor, reference, false);
        }
        if !actor.mailbox.inventory(accept, 1) {
            self.events.emit(Outcome::Rejected(event));
            return Err(Error::Length);
        }
        // A later impact must not combine reports from opposite sides
        // of a control transition.
        self.windows
            .reports
            .retain(|_, half| half.pair.window.square != square);
        controls.pending.push(Pending {
            event,
            reference,
            transition,
            deadline: Instant::now() + time,
            done: Some(done),
            confirmed: request.kind == ObjectActionKind::Curtain,
            projection: projection.into(),
            initial_curtain,
            result: None,
        });
        self.events.emit(Outcome::Started(event, time));
        Ok(())
    }

    /// Confirms a pending client animation using `body` from its own `session`.
    ///
    /// # Errors
    ///
    /// Rejects unsupported, premature, late, foreign and duplicate claims.
    pub(in crate::udp::replication::services) fn pane_report(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        if self.riding(session) {
            return Err(Error::Field);
        }
        let report = WindowReport::decode_world(body)?;
        let controls = &mut self.windows.openings;
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        let p = controls
            .pending
            .iter_mut()
            .find(|p| p.event.session == session)
            .ok_or(Error::Index)?;
        if p.confirmed
            || p.done.is_some()
            || p.deadline <= Instant::now()
            || p.transition.object != report.object
            || p.transition.after.open != report.open
            || !p.transition.authorized(actor, &controls.states)
        {
            return Err(Error::Field);
        }
        p.confirmed = true;
        Ok(())
    }

    /// Publishes `pending` after a successful `committed` result or ends the private action.
    fn finish_opening(&mut self, pending: Pending, committed: bool) {
        let Pending {
            event,
            reference,
            transition,
            done,
            projection,
            initial_curtain,
            ..
        } = pending;
        let square = transition.object.square;
        let key = chunk(square);
        let curtain = transition.object.index != transition.before.index;
        let slot = transition.before.slot + u8::from(curtain);
        if let Some(actor) = self.members.get_mut(&event.session)
            && let Some(body) = done
        {
            let sent = if committed {
                actor.mailbox.inventory(body, 1)
            } else {
                Self::refuse(actor, reference, false).is_ok()
            };
            if !sent {
                actor.changes = None;
            }
        }
        if committed {
            let controls = &mut self.windows.openings;
            if transition.initial {
                let entries = controls.chunks.entry(key).or_default();
                entries.push(None);
                if initial_curtain.is_some() {
                    entries.push(initial_curtain);
                }
            }
            controls.states.insert(square, transition.after);
            if let Some(record) = controls
                .chunks
                .get_mut(&key)
                .and_then(|entries| entries.get_mut(usize::from(slot)))
            {
                *record = Some(projection);
            } else {
                tracing::error!(?square, slot, "committed window has no projection");
            }
        } else if transition.initial
            && pending.confirmed
            && let Some(actor) = self.members.get_mut(&event.session)
        {
            // No authoritative earlier lock exists for a correction.
            actor.changes = None;
        }
        for (&session, viewer) in &self.members {
            // The actor already changed an animated pane. A failed
            // animation uses the existing projection as a correction.
            let send = if committed {
                curtain || session != event.session
            } else {
                !transition.initial && !curtain && session == event.session && pending.confirmed
            };
            if send && in_floor_window(viewer, square) {
                let next = self.windows.chunks.get(&key).map_or(0, Vec::len);
                self.windows
                    .cursors
                    .entry(session)
                    .or_default()
                    .entry(key)
                    .or_insert(Playback {
                        next,
                        ..Playback::default()
                    })
                    .openings |= 1_u128 << slot;
            }
        }
        self.events.emit(if committed {
            Outcome::Applied(event)
        } else {
            Outcome::Rejected(event)
        });
    }

    /// Polls accepted operations and submits changes to `jobs` for `reset`.
    pub(super) fn settle_openings(&mut self, jobs: &mpsc::Sender<Work>, reset: i32) {
        let now = Instant::now();
        let mut i = 0;
        while let Some(p) = self.windows.openings.pending.get(i) {
            let session = p.event.session;
            let riding = self.riding(session);
            let Some(p) = self.windows.openings.pending.get_mut(i) else {
                break;
            };
            let actor = self.members.get_mut(&session).filter(|_| !riding);
            if let Some(committed) =
                p.advance(actor, &self.windows.openings.states, jobs, reset, now)
            {
                let completed = self.windows.openings.pending.swap_remove(i);
                self.finish_opening(completed, committed);
            } else {
                i += 1;
            }
        }
    }

    /// Drains submitted writes and cancels all remaining reservations at shutdown.
    pub(super) async fn drain_openings(&mut self) {
        while let Some(mut pending) = self.windows.openings.pending.pop() {
            if let Some(result) = pending.result.take() {
                let committed = result.await.unwrap_or_else(|error| {
                    tracing::error!(%error,object=?pending.transition.object,"window transition shutdown result lost");
                    false
                });
                self.finish_opening(pending, committed);
            } else {
                self.events.emit(Outcome::Cancelled(pending.event));
            }
        }
    }
}
