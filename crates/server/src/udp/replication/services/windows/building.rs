//! Physical construction slots, live edge ownership and per-viewer replay.

use super::*;
use protocol::objects::construction::{Barricade, Facing, Wall, WallKind};
use std::collections::BTreeSet;
use world::geometry::{
    collision::Surface,
    edits::{Record, Shape},
    single_door, structures,
};

/// Returns the wire address for `point` without narrowing its floor silently.
///
/// # Errors
///
/// Rejects floors outside the signed byte range.
fn address([x, y, z]: [i32; 3]) -> Result<Square, Error> {
    Ok(Square {
        x,
        y,
        z: i8::try_from(z).map_err(|_| Error::Index)?,
    })
}

/// Returns the edge owner of `object` on a signed floor.
fn location(object: Object) -> [i32; 3] {
    let Square { x, y, z } = object.square;
    [x, y, i32::from(z)]
}

/// Resolves `row` to a map object with an independently checked ordinal.
///
/// # Errors
///
/// Rejects an unrepresentable physical address.
fn physical(row: Record) -> Result<Object, Error> {
    Ok(Object {
        square: address(row.square())?,
        index: row.ordinal().ok_or(Error::Index)?,
    })
}

/// Selects ordered map deltas when a viewer goes from `old` to `new`.
///
/// For a rebuilt base wall, a new viewer must first remove the original.
/// Deletion of a temporary wall restores the base without a tombstone.
///
/// # Errors
///
/// Rejects unrepresentable positions, health or ordinal values before publication.
fn delta(old: Option<Record>, new: Option<Record>) -> Result<Vec<(Body, u8)>, Error> {
    let mut messages = Vec::new();
    if old == new {
        return Ok(messages);
    }
    let update = matches!((old,new),(Some(a),Some(b))
        if a.host==b.host && a.index==b.index && a.north==b.north &&
        matches!((a.shape,b.shape),(Shape::Boards{opposite:x,..},Shape::Boards{opposite:y,..}) if x==y));
    if !update {
        let remove = match old {
            Some(row) => (!matches!(row.shape, Shape::Removed)).then_some(row),
            None => new.filter(|r| {
                !matches!(r.shape, Shape::Boards { .. })
                    && structures::wall(r.host, r.index).is_some()
            }),
        };
        if let Some(row) = remove {
            messages.push((
                Body::from(Response::RemoveItem(physical(row)?).encode()?.as_slice()),
                1,
            ));
        }
    }
    if let Some(row) = new {
        let object = physical(row)?;
        match row.shape {
            Shape::Removed => {}
            Shape::Wall { level, health } => {
                let kind = match level {
                    0 => WallKind::Frame,
                    1 => WallKind::Level1,
                    2 => WallKind::Level2,
                    3 => WallKind::Level3,
                    _ => return Err(Error::Field),
                };
                let (_, sprite) =
                    crate::registry::wall_face(kind, row.north).ok_or(Error::Field)?;
                let wall = Wall {
                    object,
                    north: row.north,
                    kind,
                    sprite,
                    max_health: health,
                    health,
                };
                messages.push((wall.encode()?.into(), 1));
            }
            Shape::Boards { opposite, planks } => {
                let facing = match (row.north, opposite) {
                    (true, false) => Facing::North,
                    (true, true) => Facing::South,
                    (false, false) => Facing::West,
                    (false, true) => Facing::East,
                };
                let board = Barricade {
                    object,
                    facing,
                    planks,
                };
                messages.push(if update {
                    (board.update()?.into(), 0)
                } else {
                    (board.encode()?.into(), 1)
                });
            }
        }
    }
    Ok(messages)
}

/// Previously introduced physical addresses and coalesced work for one generation.
#[derive(Default)]
struct View {
    /// Last absolute record queued to this viewer by chunk and square.
    shown: HashMap<[i32; 2], HashMap<Square, Record>>,
    /// Includes distant records with a pending change, bounded per generation.
    count: usize,
    /// Slots whose current contents should be checked when capacity permits.
    waiting: BTreeSet<[i32; 3]>,
}

/// One record per changed physical square, indexed for local and chunk queries.
#[derive(Default)]
pub(in crate::udp::replication) struct Layer {
    /// Absolute state by the square containing the special object.
    slots: HashMap<[i32; 3], Record>,
    /// Current addresses in each affected chunk, including demolition markers.
    chunks: HashMap<[i32; 2], HashSet<Square>>,
    /// Knowledge scoped to a connected generation.
    views: HashMap<SessionId, View>,
}

/// Bounded reads on the simulation owner.
impl Layer {
    /// Returns the last committed replacement at `point`, if any.
    pub(in crate::udp::replication) fn at(&self, point: [i32; 3]) -> Option<Record> {
        self.slots.get(&point).copied()
    }

    /// Checks the physical `square` for a change that invalidates a proposed object index.
    pub(in crate::udp::replication) fn occupied(&self, square: Square) -> bool {
        self.slots
            .contains_key(&[square.x, square.y, i32::from(square.z)])
    }

    /// Finds all records affecting `host` including boards across a chunk boundary.
    fn affecting(&self, host: [i32; 3]) -> impl Iterator<Item = Record> + '_ {
        let [x, y, z] = host;
        [
            host,
            [x.saturating_sub(1), y, z],
            [x, y.saturating_sub(1), z],
        ]
        .into_iter()
        .filter_map(|p| self.at(p))
        .filter(move |r| r.host == host)
    }

    /// Checks both sides of the specific `object`.
    pub(in crate::udp::replication) fn boarded(&self, object: Object) -> bool {
        self.affecting(location(object))
            .any(|r| r.index == object.index && matches!(r.shape, Shape::Boards { .. }))
    }

    /// Overlays every record owning the edge at `point` onto `surface`.
    pub(in crate::udp::replication) fn apply(&self, point: [i32; 3], surface: &mut Surface) {
        if !self.slots.is_empty() {
            for row in self.affecting(point) {
                row.apply(surface);
            }
        }
    }

    /// Checks both wire projections before policy or startup disclosure.
    ///
    /// # Errors
    ///
    /// Rejects stale snapshots, invalid replacements or unencodable deltas.
    pub(in crate::udp::replication) fn verify(
        &self,
        before: Option<Record>,
        after: Option<Record>,
    ) -> Result<(), Error> {
        let row = after.or(before).ok_or(Error::Field)?;
        if self.at(row.square()) != before
            || before == after
            || before.is_some_and(|r| r.square() != row.square())
            || after.is_some_and(|r| !r.valid())
            || (before.is_none() && self.slots.len() >= crate::profiles::building::LIMIT)
        {
            return Err(Error::Field);
        }
        delta(before, after)?;
        delta(None, after)?;
        Ok(())
    }

    /// Installs `after` at the checked `square` on successful commit.
    fn set(&mut self, square: Square, after: Option<Record>) {
        let key = chunk(square);
        if let Some(row) = after {
            self.slots.insert(row.square(), row);
            self.chunks.entry(key).or_default().insert(square);
        } else {
            self.slots
                .remove(&[square.x, square.y, i32::from(square.z)]);
            if let Some(set) = self.chunks.get_mut(&key) {
                set.remove(&square);
                if set.is_empty() {
                    self.chunks.remove(&key);
                }
            }
        }
    }

    /// Installs `after` and immediately projects the changed `square` to nearby `members`.
    pub(in crate::udp::replication) fn publish(
        &mut self,
        square: Square,
        after: Option<Record>,
        members: &mut HashMap<SessionId, Presence>,
    ) {
        self.set(square, after);
        for (&session, actor) in members {
            if in_floor_window(actor, square) {
                let view = self.views.entry(session).or_default();
                if !view.send(actor, square, after) {
                    tracing::debug!(
                        client_id = session.0,
                        ?square,
                        "construction update requires reload"
                    );
                    actor.changes = None;
                }
            }
        }
    }

    /// Coalesces current slots and missed removals in `key` for `session`.
    pub(super) fn schedule(&mut self, session: SessionId, key: [i32; 2]) {
        let present = self.chunks.get(&key);
        if present.is_none() && !self.views.contains_key(&session) {
            return;
        }
        let view = self.views.entry(session).or_default();
        let known = view.shown.get(&key);
        for &s in present
            .into_iter()
            .flatten()
            .chain(known.into_iter().flat_map(|m| m.keys()))
        {
            let point = [s.x, s.y, i32::from(s.z)];
            if self.slots.get(&point) != known.and_then(|m| m.get(&s)) {
                view.waiting.insert(point);
            }
        }
    }

    /// Paces backlog to four physical slots per viewer from `members` on each tick.
    pub(super) fn deliver(&mut self, members: &mut HashMap<SessionId, Presence>) {
        for (session, view) in &mut self.views {
            let Some(actor) = members.get_mut(session) else {
                continue;
            };
            for _ in 0..4 {
                if actor.mailbox.tx.capacity() < 2 {
                    break;
                }
                let Some(point) = view.waiting.pop_first() else {
                    break;
                };
                let Ok(square) = address(point) else {
                    tracing::error!(?point, "invalid pending construction square");
                    continue;
                };
                if in_floor_window(actor, square)
                    && !view.send(actor, square, self.slots.get(&point).copied())
                {
                    tracing::debug!(
                        client_id = session.0,
                        ?square,
                        "construction replay requires reload"
                    );
                    actor.changes = None;
                    break;
                }
            }
        }
    }

    /// Returns whether any slots or outstanding removals can affect a viewer.
    pub(super) fn is_empty(&self) -> bool {
        self.slots.is_empty() && self.views.is_empty()
    }

    /// Releases the projection history for `session`.
    pub(super) fn depart(&mut self, session: SessionId) {
        self.views.remove(&session);
    }
}

/// Ordered, duplicate-free projection for a generation.
impl View {
    /// Enqueues `after` for `actor` on `square` only when the complete change fits.
    fn send(&mut self, actor: &Presence, square: Square, after: Option<Record>) -> bool {
        let key = chunk(square);
        let before = self
            .shown
            .get(&key)
            .and_then(|set| set.get(&square))
            .copied();
        if before.is_none() && after.is_some() && self.count >= crate::profiles::building::LIMIT {
            return false;
        }
        let Ok(messages) = delta(before, after) else {
            tracing::error!(?before, ?after, "invalid committed construction delta");
            return false;
        };
        if actor.mailbox.tx.capacity() < messages.len()
            || !messages
                .into_iter()
                .all(|(body, channel)| actor.mailbox.inventory(body, channel))
        {
            return false;
        }
        if let Some(row) = after {
            if self
                .shown
                .entry(key)
                .or_default()
                .insert(square, row)
                .is_none()
            {
                self.count += 1;
            }
        } else if let Some(set) = self.shown.get_mut(&key) {
            if set.remove(&square).is_some() {
                self.count = self.count.saturating_sub(1);
            }
            if set.is_empty() {
                self.shown.remove(&key);
            }
        }
        true
    }
}

/// Cross-checks construction against the other mutable layers.
impl Changes {
    /// Checks a closed, idle opening at `object`, including initially open doors.
    pub(in crate::udp::replication) fn can_board(&self, object: Object) -> bool {
        let s = object.square;
        !self.openings.reserved(s)
            && !self.openings.is_open(s, object.index)
            && !self.pending.iter().any(|p| p.pair.window == object)
            && !self.doors.reserved(object)
            && !self.doors.committed_open(object).unwrap_or_else(|| {
                single_door(location(object), object.index)
                    .is_some_and(|door| door.edge.initially_open)
            })
    }

    /// Loads and cross-checks the construction layer for `reset` from `db`.
    ///
    /// # Errors
    ///
    /// Rejects duplicate slots, inconsistent openings or invalid map projections.
    pub(super) fn load_building(&mut self, db: &Connection, reset: i32) -> anyhow::Result<()> {
        for row in crate::profiles::building::load(db, reset)? {
            let square = address(row.square())?;
            if matches!(row.shape, Shape::Boards { .. }) {
                let object = Object {
                    square: address(row.host)?,
                    index: row.index,
                };
                anyhow::ensure!(
                    self.can_board(object),
                    "open or unknown barricade host {object:?}"
                );
            }
            self.edits.verify(None, Some(row))?;
            self.edits.set(square, Some(row));
        }
        Ok(())
    }
}
