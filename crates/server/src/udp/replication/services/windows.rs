//! Signed-floor pane and glass changes and requested door and window snapshots.
//!
//! A single append commits each impact. Only an unobstructed opposite
//! tile receives glass. The two messages may cross a chunk boundary.

use super::*;
use crate::{
    events::EventManager,
    udp::{
        auth::Work,
        replication::items::{chunk, floor_center, in_floor_window},
    },
};
use protocol::{
    character::Inventory,
    equipment::{ActionId, Packet, smash_window},
    objects::{Object, Request as ObjectRequest, Response, Square},
};
use rusqlite::{Connection, TransactionBehavior, params};
use std::collections::{BTreeMap, HashSet};
use tokio::sync::oneshot;
use world::{
    geometry::{Landing, pane, window_landing},
    simulation::PlayerId,
};

mod barriers;
mod building;
pub(in crate::udp) mod doors;
mod landing;
mod levels;
mod locks;
pub(in crate::udp) mod openings;
mod timed;
use timed::{Impact, Timed};

/// A checked pane, the authorized side and its corresponding landing.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Pair {
    /// Host of the intact pane in the base map.
    window: Object,
    /// Player tile at authorization, rechecked immediately before submission.
    origin: Square,
    /// Landing across the pane from the actor.
    opposite: Square,
    /// The checked landing surface permits loose glass.
    clear: bool,
    /// Current furniture revision when the landing can be changed.
    support: landing::Support,
}

/// Resolves each half against the same immutable address index.
impl Pair {
    /// Returns the ground-level pair for a known `window`, or no authority.
    fn resolve(window: Object) -> Option<Self> {
        let Square { x, y, z } = window.square;
        let (clear, [x, y, _]) = match window_landing([x, y, i32::from(z)], window.index)? {
            Landing::Clear(tile) => (true, tile),
            Landing::Bed(tile) => (false, tile),
        };
        Some(Self {
            window,
            origin: window.square,
            opposite: Square { x, y, z },
            clear,
            support: landing::Support::Fixed,
        })
    }

    /// Resolves `window` from its north or west neighbor when `reverse` is true.
    ///
    /// Both sides require a known base-map pane at the exact object index.
    fn directed(window: Object, reverse: bool) -> Option<Self> {
        let Square { x, y, z } = window.square;
        let mut support = landing::Support::Fixed;
        let (sides, landing) = if let Some(site) = levels::resolve(window) {
            let level = site.active?;
            // An empty upper-story square cannot serve as the actor's
            // approach even if the other side is a verified indoor tile.
            if (reverse && !level.sides.opposite_clear) || (!reverse && !level.sides.host_clear) {
                return None;
            }
            if !reverse && site.condition == world::geometry::WindowCondition::Mutable {
                support = landing::Support::Vacant;
            }
            (level.sides, site.landing)
        } else {
            let sides = pane([x, y, i32::from(z)], window.index)?;
            (sides, sides)
        };
        let [x, y, _] = sides.opposite;
        let neighbor = Square { x, y, z };
        let (origin, opposite, clear) = if reverse {
            (neighbor, window.square, landing.host_clear)
        } else {
            (window.square, neighbor, landing.opposite_clear)
        };
        Some(Self {
            window,
            origin,
            opposite,
            clear,
            support,
        })
    }

    /// Returns the landing square only when loose glass may be created.
    fn glass(self) -> Option<Square> {
        self.clear.then_some(self.opposite)
    }

    /// Returns the pair and whether `body` reports the pane rather than glass.
    ///
    /// # Errors
    ///
    /// Rejects unrecognized actions, unsupported object indices and stray glass.
    fn report(body: &[u8]) -> Result<(Self, bool), Error> {
        match ObjectRequest::decode(body)? {
            ObjectRequest::SmashWindow(window) => Ok((
                Self::resolve(window)
                    .filter(|pair| pair.clear)
                    .ok_or(Error::Index)?,
                true,
            )),
            ObjectRequest::AddBrokenGlass(glass) => {
                let Square { x, y, z } = glass;
                let pair = [(x + 1, y), (x, y + 1)].into_iter().find_map(|(x, y)| {
                    Self::resolve(Object {
                        square: Square { x, y, z },
                        index: 2,
                    })
                    .filter(|pair| pair.glass() == Some(glass))
                });
                Ok((pair.ok_or(Error::Index)?, false))
            }
            _ => Err(Error::Message),
        }
    }

    /// Confirms `actor` is an admitted character still on the authorized side.
    fn player(self, actor: &Presence) -> Option<PlayerId> {
        let Square { x, y, z } = self.origin;
        let host = [
            f32::from(u16::try_from(x).ok()?),
            f32::from(u16::try_from(y).ok()?),
            f32::from(z),
        ];
        (actor.position.map(f32::floor) == host).then_some(actor.inventory.as_ref()?.0)
    }

    /// Builds the pane and optional glass for replay on the respective chunks.
    ///
    /// # Errors
    ///
    /// Rejects an unencodable address before storage or publication.
    fn messages(self) -> Result<(Body, Option<Body>), Error> {
        let pane = Response::SmashWindow(self.window).encode()?.into();
        let glass = self
            .glass()
            .map(|square| Response::AddBrokenGlass(square).encode())
            .transpose()?
            .map(Body::from);
        Ok((pane, glass))
    }
}

/// Worker input for one atomic paired change.
pub(in crate::udp) struct Job {
    /// Optional closed-pane revision retained through the impact.
    control: Option<openings::State>,
    /// Optional bare-hand injury committed in the same transaction.
    impact: Option<Arc<Impact>>,
    /// Active reset at submission.
    reset: i32,
    /// Authenticated account owning the primary character.
    player: PlayerId,
    /// Verified host and opposite square.
    pair: Pair,
    /// Reports durable completion to the tick.
    reply: oneshot::Sender<bool>,
}

/// SQLite operations executed off the tick.
impl Job {
    /// Writes one row to `db` only for a current reset and existing character.
    ///
    /// # Errors
    ///
    /// A stale reset, duplicate change, missing character or SQL failure aborts the transaction.
    fn save(&self, db: &mut Connection) -> anyhow::Result<()> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (seed, created): (i64, u32) = tx.query_row(
            "SELECT seed,created_at FROM world_state WHERE id=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        anyhow::ensure!(
            world::World::new(seed.cast_unsigned(), created).reset_id == self.reset,
            "window reset changed"
        );
        let Pair {
            window,
            origin,
            opposite,
            clear,
            ..
        } = self.pair;
        self.pair.save_surface(&tx, self.reset)?;
        let duplicate: bool = tx.query_row(
            "SELECT (?4=0 AND EXISTS(SELECT 1 FROM smashed_windows WHERE reset_id=?1 AND x=?2 AND y=?3
             UNION ALL SELECT 1 FROM smashed_windows_over_beds WHERE reset_id=?1 AND x=?2 AND y=?3
             UNION ALL SELECT 1 FROM window_impacts WHERE reset_id=?1 AND x=?2 AND y=?3
             UNION ALL SELECT 1 FROM shopfront_impacts WHERE reset_id=?1 AND x=?2 AND y=?3))
             OR EXISTS(SELECT 1 FROM level_window_impacts WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5
             UNION ALL SELECT 1 FROM level_corner_impacts WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5)",
            params![self.reset, window.square.x, window.square.y,window.square.z,window.index],
            |row| row.get(0),
        )?;
        anyhow::ensure!(!duplicate, "window already broken");
        openings::retire(&tx, self.reset, window, self.control)?;
        let n = if let Some(site) = levels::resolve(window) {
            tx.execute(
                levels::impact_insert(site.secondary),
                params![
                    self.reset,
                    window.square.x,
                    window.square.y,
                    window.square.z,
                    window.index,
                    origin != window.square,
                    opposite.x,
                    opposite.y,
                    clear,
                    self.player.0
                ],
            )?
        } else if window.index == 1 {
            tx.execute(
                "INSERT INTO shopfront_impacts(reset_id,x,y,reversed,target_x,target_y)
                 SELECT ?1,?2,?3,?4,?5,?6 FROM characters WHERE player_id=?7 AND reset_id=?1 AND slot=0",
                params![self.reset,window.square.x,window.square.y,origin != window.square,
                    opposite.x,opposite.y,self.player.0],
            )?
        } else if Pair::resolve(window) != Some(self.pair) {
            tx.execute(
                "INSERT INTO window_impacts(reset_id,x,y,object_index,reversed,target_x,target_y,clear)
                 SELECT ?1,?2,?3,?4,?5,?6,?7,?8 FROM characters WHERE player_id=?9 AND reset_id=?1 AND slot=0",
                params![self.reset,window.square.x,window.square.y,window.index,
                    origin != window.square, opposite.x,opposite.y,clear,self.player.0],
            )?
        } else {
            let insert = if clear {
                "INSERT INTO smashed_windows(reset_id,x,y,glass_x,glass_y)
             SELECT ?1,?2,?3,?4,?5 FROM characters WHERE player_id=?6 AND reset_id=?1 AND slot=0"
            } else {
                "INSERT INTO smashed_windows_over_beds(reset_id,x,y,bed_x,bed_y)
             SELECT ?1,?2,?3,?4,?5 FROM characters WHERE player_id=?6 AND reset_id=?1 AND slot=0"
            };
            tx.execute(
                insert,
                params![
                    self.reset,
                    window.square.x,
                    window.square.y,
                    opposite.x,
                    opposite.y,
                    self.player.0
                ],
            )?
        };
        anyhow::ensure!(n == 1, "window owner no longer active");
        if let Some(impact) = &self.impact {
            crate::udp::join::wound::save(
                &tx,
                self.player,
                self.reset,
                &impact.before,
                &impact.after,
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Executes this change on the blocking `db` owner and sends the transaction result once.
    pub(in crate::udp) fn run(self, db: &mut Connection) {
        let result = self.save(db);
        if let Err(error) = &result {
            tracing::error!(player_id=self.player.0,reset_id=self.reset,window=?self.pair.window,%error,"window change failed");
        }
        if self.reply.send(result.is_ok()).is_err() {
            tracing::error!(player_id=self.player.0,window=?self.pair.window,"window change owner stopped");
        }
    }
}

/// One incomplete report retained for at most a second per active session.
struct Half {
    /// Both expected addresses, derived from the first report.
    pair: Pair,
    /// True if the missing report is glass.
    smash: bool,
    /// Deadline fixed by the first report, even across duplicates.
    until: Instant,
}

/// An approved pane reservation held until durable completion or cancellation.
struct Pending {
    /// Exact pre-strike control, absent on unmanaged panes.
    control: Option<openings::State>,
    /// Optional client action to complete alongside the durable world change.
    timed: Option<Timed>,
    /// Original immutable decision.
    event: Event,
    /// Account checked again before submission.
    player: PlayerId,
    /// Matched pane and its verified opposite tile on the same floor.
    pair: Pair,
    /// Prevalidated outputs kept private until commit.
    messages: (Body, Option<Body>),
    /// Present only after handing ownership to the worker.
    result: Option<oneshot::Receiver<bool>>,
}

/// One viewer's progress through a chunk's durable changes and requested lock state.
#[derive(Default)]
struct Playback {
    /// Pending window and curtain state entries, two per square at most.
    openings: u128,
    /// Door slots changed after the normal cursor already passed them.
    updated_doors: std::collections::BTreeSet<usize>,
    /// A sibling chunk requested only the linked double-door slots.
    linked_only: bool,
    /// Next pane, glass, door or static lamp projection to publish.
    next: usize,
    /// One explicit ID 216 request awaits the cached lock snapshot.
    locks: bool,
}

/// Sparse edits for the active reset with bounded report assembly and delivery.
#[derive(Default)]
pub(in crate::udp) struct Changes {
    /// The owner installed this reset's complete map before opening admission.
    pub(in crate::udp) mapped: bool,
    /// Committed physical slots, edge owners and viewer knowledge.
    pub(in crate::udp::replication) edits: building::Layer,
    /// A committed pane can never be smashed again in this reset.
    broken: HashSet<(Square, i16)>,
    /// Two adjacent windows can share the same glass landing.
    glass: HashSet<Square>,
    /// Append-only per-chunk playback lists, indexed by tile coordinates divided by eight.
    chunks: HashMap<[i32; 2], Vec<Body>>,
    /// Next unsent entry per nearby chunk for generations awaiting playback.
    cursors: HashMap<SessionId, BTreeMap<[i32; 2], Playback>>,
    /// Current committed door and window ID 215 snapshots indexed by host chunk.
    locks: HashMap<[i32; 2], Body>,
    /// Explicitly enabled ordinary doors and outstanding worker proposals.
    doors: doors::Controls,
    /// Verified intact panes and attached curtains.
    openings: openings::Openings,
    /// At most one unmatched report per connected generation.
    reports: HashMap<SessionId, Half>,
    /// Prevents retransmission of cancelled or failed actions from re-running policy.
    attempted: HashMap<SessionId, HashSet<Square>>,
    /// At most one action per actor and one per pane, capped globally.
    pending: Vec<Pending>,
}

/// Durable startup, publication and generation retirement.
impl Changes {
    /// Restores only `reset` from `db` on a blocking worker before admission.
    ///
    /// # Errors
    ///
    /// Rejects schema errors, duplicate panes, stale landings or inconsistent lock rows.
    pub(in crate::udp) fn load(db: &Connection, reset: i32) -> anyhow::Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS smashed_windows(
              revision INTEGER PRIMARY KEY,
              reset_id INTEGER NOT NULL,
              x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
              y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
              glass_x INTEGER NOT NULL CHECK(glass_x BETWEEN 0 AND 65535),
              glass_y INTEGER NOT NULL CHECK(glass_y BETWEEN 0 AND 65535),
              UNIQUE(reset_id,x,y), UNIQUE(reset_id,glass_x,glass_y)
            ) STRICT;
            CREATE TABLE IF NOT EXISTS smashed_windows_over_beds(
              revision INTEGER PRIMARY KEY,
              reset_id INTEGER NOT NULL,
              x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
              y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
              bed_x INTEGER NOT NULL CHECK(bed_x BETWEEN 0 AND 65535),
              bed_y INTEGER NOT NULL CHECK(bed_y BETWEEN 0 AND 65535),
              UNIQUE(reset_id,x,y), UNIQUE(reset_id,bed_x,bed_y)
            ) STRICT;
            CREATE TABLE IF NOT EXISTS window_locks(
              reset_id INTEGER NOT NULL,
              x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
              y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
              object_index INTEGER NOT NULL CHECK(object_index IN (2,3)),
              locked INTEGER NOT NULL CHECK(locked IN (0,1)),
              PRIMARY KEY(reset_id,x,y)
            ) STRICT;
            CREATE TABLE IF NOT EXISTS shopfront_impacts(
              revision INTEGER PRIMARY KEY,
              reset_id INTEGER NOT NULL,
              x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
              y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
              reversed INTEGER NOT NULL CHECK(reversed IN (0,1)),
              target_x INTEGER NOT NULL CHECK(target_x BETWEEN 0 AND 65535),
              target_y INTEGER NOT NULL CHECK(target_y BETWEEN 0 AND 65535),
              UNIQUE(reset_id,x,y)
            ) STRICT;
            CREATE TABLE IF NOT EXISTS window_impacts(
              revision INTEGER PRIMARY KEY,
              reset_id INTEGER NOT NULL,
              x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
              y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
              object_index INTEGER NOT NULL CHECK(object_index IN (2,3)),
              reversed INTEGER NOT NULL CHECK(reversed IN (0,1)),
              target_x INTEGER NOT NULL CHECK(target_x BETWEEN 0 AND 65535),
              target_y INTEGER NOT NULL CHECK(target_y BETWEEN 0 AND 65535),
              clear INTEGER NOT NULL CHECK(clear IN (0,1)),
              UNIQUE(reset_id,x,y)
            ) STRICT;",
        )?;
        levels::prepare(db)?;
        let mut query = db.prepare(
            "SELECT x,y,glass_x,glass_y,1 AS clear,revision,2,0,0,0,0 FROM smashed_windows WHERE reset_id=?1
             UNION ALL
             SELECT x,y,bed_x,bed_y,0,revision,2,0,0,0,0 FROM smashed_windows_over_beds WHERE reset_id=?1
             UNION ALL
             SELECT x,y,target_x,target_y,clear,revision,object_index,reversed,1,0,0 FROM window_impacts WHERE reset_id=?1
             UNION ALL
             SELECT x,y,target_x,target_y,1,revision,1,reversed,1,0,0 FROM shopfront_impacts WHERE reset_id=?1
             UNION ALL
             SELECT x,y,target_x,target_y,clear,revision,object_index,reversed,1,z,1 FROM level_window_impacts WHERE reset_id=?1
             UNION ALL
             SELECT x,y,target_x,target_y,clear,revision,object_index,reversed,1,z,2 FROM level_corner_impacts WHERE reset_id=?1
             ORDER BY clear DESC,revision",
        )?;
        let mut rows = query.query([reset])?;
        let mut changes = Self::default();
        let mut verified = HashMap::new();
        let mut history_rows = 0_i64;
        while let Some(row) = rows.next()? {
            let square = Square {
                x: row.get(0)?,
                y: row.get(1)?,
                z: row.get(9)?,
            };
            let window = Object {
                square,
                index: row.get(6)?,
            };
            let source = levels::resolve(window).map_or(0, |site| 1 + u8::from(site.secondary));
            anyhow::ensure!(
                source == row.get::<_, u8>(10)?
                    && row.get::<_, u8>(7)? <= 1
                    && row.get::<_, u8>(4)? <= 1,
                "invalid window source at {square:?}"
            );
            let pair = if row.get::<_, bool>(8)? {
                Pair::directed(window, row.get(7)?)
            } else {
                Pair::resolve(window)
            }
            .ok_or(Error::Index)?
            .restored(db, reset)?;
            let opposite = Square {
                x: row.get(2)?,
                y: row.get(3)?,
                z: square.z,
            };
            anyhow::ensure!(
                pair.opposite == opposite
                    && pair.clear == row.get::<_, bool>(4)?
                    && !changes.broken.contains(&(square, window.index)),
                "inconsistent window change at {square:?}"
            );
            if source == 0 {
                verified.insert(square, window.index);
            }
            if matches!(pair.support, landing::Support::Occupied { .. }) {
                history_rows += 1;
            }
            changes.insert(pair, pair.messages()?, &HashMap::new());
        }
        let recorded: i64 = db.query_row(
            "SELECT count(*) FROM window_landing_furniture WHERE reset_id=?1",
            [reset],
            |row| row.get(0),
        )?;
        anyhow::ensure!(history_rows == recorded, "orphan window landing history");
        changes.openings.load(db, reset, &changes.broken)?;
        changes.locks = locks::load(db, reset, verified, &mut changes.doors)?;
        changes.restore_map_doors(db, reset)?;
        changes.load_building(db, reset)?;
        Ok(changes)
    }

    /// Checks the current reservation for the window on `square`.
    pub(in crate::udp::replication) fn reserved_pane(&self, square: Square) -> bool {
        self.openings.reserved(square)
    }

    /// Returns whether `square` contains loose glass committed in this reset.
    pub(in crate::udp::replication) fn has_glass(&self, square: Square) -> bool {
        self.glass.contains(&square)
    }

    /// Holds a variable landing `square` until a pending impact resolves.
    pub(in crate::udp::replication) fn reserves_landing(&self, square: Square) -> bool {
        self.pending.iter().any(|pending| {
            pending.pair.support != landing::Support::Fixed && pending.pair.opposite == square
        })
    }

    /// Adds the immutable map `lamps` once after restoring the current world.
    ///
    /// Reuse the reliable chunk queue without replacing any committed
    /// window changes, altering their indices or treating lamps as impacts.
    pub(in crate::udp) fn with_lamps(mut self, lamps: &[crate::registry::Lamp]) -> Self {
        for lamp in lamps {
            self.chunks
                .entry(chunk(lamp.square))
                .or_default()
                .push(lamp.body.clone());
        }
        self
    }

    /// Builds reset-specific indoor sprite introductions on the startup worker.
    ///
    /// Each host has a single plant at object one. Keep the same placement
    /// constraints and vary only the appearance within the supported family.
    ///
    /// # Errors
    ///
    /// Invalid indexed coordinates abort startup before publishing the world.
    pub(in crate::udp) fn with_indoor_plants(mut self, reset: i32) -> Result<Self, Error> {
        for [x, y] in world::geometry::indoor_plants() {
            let square = Square { x, y, z: 0 };
            let style = (reset ^ x ^ y.rotate_left(1)) & 3;
            let body = Response::Sprite {
                object: Object { square, index: 1 },
                sprite: protocol::objects::SpriteId(69641 + style),
            }
            .encode()?;
            self.chunks
                .entry(chunk(square))
                .or_default()
                .push(body.into());
        }
        Ok(self)
    }

    /// Reports whether there are no pane, door, glass, plant or lamp states to replay on movement.
    pub(in crate::udp::replication) fn is_empty(&self) -> bool {
        self.chunks.is_empty() && self.edits.is_empty()
    }

    /// Reports whether ID 216 can request any registered object snapshot.
    pub(in crate::udp::replication) fn has_snapshots(&self) -> bool {
        !self.is_empty() || !self.locks.is_empty() || !self.openings.is_empty()
    }

    /// Appends committed `messages` for `pair` and queues nearby `members`.
    fn insert(
        &mut self,
        pair: Pair,
        messages: (Body, Option<Body>),
        members: &HashMap<SessionId, Presence>,
    ) {
        self.broken.insert((pair.window.square, pair.window.index));
        let pane = (pair.window.square, messages.0);
        let glass = pair
            .glass()
            .zip(messages.1)
            .filter(|(at, _)| self.glass.insert(*at));
        for (square, body) in std::iter::once(pane).chain(glass) {
            let key = chunk(square);
            let list = self.chunks.entry(key).or_default();
            let next = list.len();
            list.push(body);
            for (&session, member) in members {
                if in_floor_window(member, square) {
                    self.cursors
                        .entry(session)
                        .or_default()
                        .entry(key)
                        .or_insert(Playback {
                            next,
                            ..Playback::default()
                        });
                }
            }
        }
    }

    /// Schedules a nearby `key` for `session`, coalescing repeated requests.
    pub(in crate::udp::replication) fn schedule(&mut self, session: SessionId, key: [i32; 2]) {
        self.edits.schedule(session, key);
        self.schedule_links(session, key);
        if self.chunks.contains_key(&key) {
            let cursor = self
                .cursors
                .entry(session)
                .or_default()
                .entry(key)
                .or_default();
            if cursor.linked_only {
                cursor.next = 0;
                cursor.updated_doors.clear();
                cursor.linked_only = false;
            }
        }
    }

    /// Replays visible `key` for `session`, including a lock snapshot only on ID 216.
    pub(in crate::udp::replication) fn schedule_request(
        &mut self,
        session: SessionId,
        key: [i32; 2],
    ) {
        self.schedule(session, key);
        let locks = self.locks.contains_key(&key);
        let openings = self.openings.mask(key);
        if locks || openings != 0 {
            let cursor = self
                .cursors
                .entry(session)
                .or_default()
                .entry(key)
                .or_default();
            cursor.locks |= locks;
            cursor.openings |= openings;
        }
    }

    /// Discards private state for `session` and reports unsubmitted actions through `events`.
    pub(in crate::udp::replication) fn depart(
        &mut self,
        session: SessionId,
        events: &EventManager,
    ) {
        self.reports.remove(&session);
        self.attempted.remove(&session);
        self.edits.depart(session);
        self.cursors.remove(&session);
        self.doors.depart(session, events);
        self.openings.cancel(session, None, events);
        self.pending.retain(|p| {
            if p.event.session == session && p.result.is_none() {
                events.emit(Outcome::Cancelled(p.event));
                return false;
            }
            true
        });
    }

    /// Paces four reliable envelopes per tick per viewer and discards distant work.
    fn deliver(&mut self, members: &HashMap<SessionId, Presence>) {
        self.cursors.retain(|id, pending| {
            let Some(actor) = members.get(id) else {
                return false;
            };
            let [cx, cy] = floor_center(actor.position);
            let radius = i32::from(actor.width / 2 + 1);
            let mut budget = actor.mailbox.tx.capacity().min(4);
            pending.retain(|key, cursor| {
                let [x, y] = *key;
                if (x - cx).abs() > radius || (y - cy).abs() > radius {
                    return false;
                }
                if cursor.locks
                    && budget > 0
                    && let Some(body) = self.locks.get(key)
                {
                    actor.mailbox.send(body.clone(), Mode::Reliable, None);
                    self.doors.introduce(*id, *key, [cx, cy]);
                    cursor.locks = false;
                    budget -= 1;
                }
                if cursor.openings != 0 {
                    self.openings
                        .deliver(*key, &mut cursor.openings, actor, &mut budget);
                }
                let Some(entries) = self.chunks.get(key) else {
                    // Snapshots may be waiting for mailbox capacity.
                    return cursor.locks || cursor.openings != 0;
                };
                // Read the latest state at delivery so multiple commits coalesce.
                while budget > 0
                    && let Some(slot) = cursor.updated_doors.pop_first()
                {
                    if !self.doors.ready(actor, *key, slot) {
                        continue;
                    }
                    let Some(body) = entries.get(slot) else {
                        tracing::error!(?key, slot, "missing committed door replay entry");
                        continue;
                    };
                    actor.mailbox.send(body.clone(), Mode::Reliable, None);
                    budget -= 1;
                }
                for body in entries.iter().skip(cursor.next).take(budget) {
                    if self.doors.ready(actor, *key, cursor.next) {
                        actor.mailbox.send(body.clone(), Mode::Reliable, None);
                        budget -= 1;
                    }
                    cursor.next += 1;
                }
                cursor.locks
                    || cursor.openings != 0
                    || !cursor.updated_doors.is_empty()
                    || cursor.next < entries.len()
            });
            !pending.is_empty()
        });
    }
}

/// Validation, reservation, commit and replay on the simulation owner.
impl Hub {
    /// Pairs `body` with a complementary report from the same `session`.
    ///
    /// # Errors
    ///
    /// Rejects unavailable panes, absent authority, invalid reports or exhausted reservations.
    pub(super) fn window_report(&mut self, session: SessionId, body: &[u8]) -> Result<(), Error> {
        let (pair, smash) = Pair::report(body)?;
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        let player = pair.player(actor).ok_or(Error::Index)?;
        let state = &mut self.windows;
        let host = pair.window.square;
        if state.edits.boarded(pair.window)
            || self.items.building_at(host)
            || state.broken.contains(&(host, pair.window.index))
            || state
                .attempted
                .get(&session)
                .is_some_and(|seen| seen.contains(&host))
            || state
                .pending
                .iter()
                .any(|p| p.pair.window.square == host || p.event.session == session)
        {
            return Ok(());
        }
        let control = state.openings.strike(pair.window, session)?;
        let now = Instant::now();
        if let Some(first) = state.reports.get(&session)
            && first.until > now
            && first.pair == pair
        {
            if first.smash == smash {
                return Ok(());
            }
        } else {
            state.reports.insert(
                session,
                Half {
                    pair,
                    smash,
                    until: now + Duration::from_secs(1),
                },
            );
            return Ok(());
        }
        state.reports.remove(&session);
        if state.pending.len() >= 128
            || state
                .attempted
                .get(&session)
                .is_some_and(|seen| seen.len() >= 128)
        {
            return Err(Error::Length);
        }
        let event = Event {
            session,
            action: Action::SmashWindow {
                reference: None,
                window: pair.window,
                glass: pair.glass(),
            },
        };
        let messages = pair.messages()?;
        let permitted = self.events.permits(event, Edit::None);
        state.attempted.entry(session).or_default().insert(host);
        if permitted {
            state.pending.push(Pending {
                control,
                timed: None,
                event,
                player,
                pair,
                messages,
                result: None,
            });
        }
        Ok(())
    }

    /// Applies a `pending` change to the live chunk index only if `committed`.
    fn finish_window(&mut self, pending: Pending, committed: bool) {
        if let Some(timed) = pending.timed
            && let Some(actor) = self.members.get_mut(&pending.event.session)
        {
            timed.complete(actor, committed);
        }
        if committed {
            if let Some(attempts) = self.windows.attempted.get_mut(&pending.event.session) {
                attempts.remove(&pending.pair.window.square);
            }
            self.windows.openings.smashed(pending.pair.window);
            self.windows
                .insert(pending.pair, pending.messages, &self.members);
            self.events.emit(Outcome::Applied(pending.event));
        } else {
            self.events.emit(Outcome::Rejected(pending.event));
        }
    }

    /// Advances reservations against `jobs` for `reset` and replays committed changes.
    pub(in crate::udp) fn settle_windows(&mut self, jobs: &mpsc::Sender<Work>, reset: i32) {
        self.settle_doors(jobs, reset);
        self.settle_openings(jobs, reset);
        let now = Instant::now();
        self.windows.reports.retain(|_, half| half.until > now);
        let mut i = 0;
        while let Some(p) = self.windows.pending.get_mut(i) {
            let committed = if let Some(rx) = &mut p.result {
                match rx.try_recv() {
                    Ok(result) => result,
                    Err(oneshot::error::TryRecvError::Empty) => {
                        i += 1;
                        continue;
                    }
                    Err(oneshot::error::TryRecvError::Closed) => {
                        tracing::error!(player_id=p.player.0,window=?p.pair.window,"lost window transaction result");
                        false
                    }
                }
            } else if !self.members.get(&p.event.session).is_some_and(|actor| {
                p.pair.player(actor) == Some(p.player)
                    && p.pair.surveyed(&self.items) == Some(p.pair)
                    && p.timed.as_ref().is_none_or(|t| t.hands_match(actor))
            }) {
                false
            } else if p.timed.as_ref().is_some_and(|t| t.deadline > now) {
                i += 1;
                continue;
            } else {
                match jobs.try_reserve() {
                    Ok(permit) => {
                        let (reply, result) = oneshot::channel();
                        p.result = Some(result);
                        permit.send(Work::Window(Job {
                            control: p.control,
                            impact: p.timed.as_ref().map(|t| t.impact.clone()),
                            reset,
                            player: p.player,
                            pair: p.pair,
                            reply,
                        }));
                        i += 1;
                        continue;
                    }
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        i += 1;
                        continue;
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => {
                        tracing::error!(player_id = p.player.0, "window change worker unavailable");
                        false
                    }
                }
            };
            let done = self.windows.pending.swap_remove(i);
            self.finish_window(done, committed);
        }
        self.windows.edits.deliver(&mut self.members);
        self.windows.deliver(&self.members);
    }

    /// Resolves submitted writes and cancels unsubmitted proposals at shutdown.
    pub(in crate::udp) async fn drain_windows(&mut self) {
        self.drain_doors().await;
        self.drain_openings().await;
        while let Some(mut pending) = self.windows.pending.pop() {
            if let Some(result) = pending.result.take() {
                let committed = result.await.unwrap_or_else(|error| {
                    tracing::error!(%error, player_id=pending.player.0, "window shutdown result lost");
                    false
                });
                self.finish_window(pending, committed);
            } else {
                self.events.emit(Outcome::Cancelled(pending.event));
            }
        }
    }
}
