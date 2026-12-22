//! Timed equipment changes staged by the tick and committed by SQLite.
//!
//! Every proposed change is isolated from live inventory until the worker
//! confirms the whole transaction. A disconnect cancels only unsubmitted
//! actions. A committed drop remains in the world after its owner leaves.

use super::{Body, Hub, Presence};
use crate::{
    events::{Action, Edit, Event, Notice},
    profiles::{self, FloorDrop, MAX_SQUARE_DROPS, MAX_WORLD_DROPS},
    udp::auth::Work,
};
use net::Mode;
use protocol::{
    character::Inventory,
    connected::{Appearance, OnlineId},
    equipment::{ActionId, Actor, Container, ItemId, Packet, Phase, Source, Unequip},
    login::Error,
    objects::{Square, floor_item},
    raknet::Channel,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot},
    time::Instant,
};
use world::simulation::{PlayerId, SessionId};

/// A conditional inventory replacement on the existing SQLite owner.
pub(in crate::udp) struct Job {
    /// Authenticated durable account.
    player: PlayerId,
    /// World reset protecting the character.
    reset: i32,
    /// Last inventory before this action, ignoring position during comparison.
    previous: Vec<u8>,
    /// Proposed serialized character.
    next: Vec<u8>,
    /// Ground insertion committed together with the inventory replacement.
    drop: Option<Arc<FloorDrop>>,
    /// Sends success only after SQLite commits.
    reply: oneshot::Sender<bool>,
}

/// Executes only on the dedicated database thread.
impl Job {
    /// Compares the stored character on `db` and reports the atomic result.
    pub(in crate::udp) fn run(self, db: &mut rusqlite::Connection) {
        let result = profiles::save_inventory(
            db,
            self.player,
            self.reset,
            &self.previous,
            &self.next,
            self.drop.as_deref(),
        );
        if let Err(error) = &result {
            tracing::error!(player_id=self.player.0,%error,"inventory save failed");
        }
        if self.reply.send(result.is_ok()).is_err() {
            tracing::debug!("inventory result arrived during shutdown");
        }
    }
}

/// Simulation-side change, waiting for its deadline or commit.
struct Pending {
    /// Original action whose final outcome must be published once.
    event: Event,
    /// Session-local request to match a cancellation.
    reference: ActionId,
    /// Earliest permitted execution.
    deadline: Instant,
    /// Candidate inventory with the original immutable records shared.
    next: Inventory,
    /// Prevalidated public appearance for future introductions.
    appearance: Appearance,
    /// Optional clothing update for the owner and observers.
    clothing: Option<Body>,
    /// Ordered notifications following a successful commit.
    replies: Vec<Body>,
    /// Optional ground placement reserved until completion.
    drop: Option<Arc<FloorDrop>>,
    /// Present after the commit is no longer cancellable.
    result: Option<oneshot::Receiver<bool>>,
}

/// One committed ground item shared by every loading observer.
struct Placed {
    /// Persistent item identity used to suppress duplicate deliveries.
    item: ItemId,
    /// Tile used for per-square capacity and insertion order.
    square: Square,
    /// Already encoded ground insertion, shared by every queued delivery.
    body: Body,
}

/// One active proposal per player and a chunk index for persisted floor items.
#[derive(Default)]
pub(super) struct Store {
    /// Hours since the simulation calendar origin.
    hours: f64,
    /// Increasing transaction state keyed by connection generation.
    pending: HashMap<SessionId, Pending>,
    /// Committed instances, grouped by eight-tile chunk.
    chunks: HashMap<[i32; 2], Vec<Placed>>,
    /// Global uniqueness check for committed dropped instances.
    ids: HashSet<ItemId>,
    /// Per-observer paced delivery scoped to the current session.
    loading: HashMap<SessionId, VecDeque<Body>>,
}

/// Returns the chunk key for `square` in the current Build 42 grid.
fn chunk(square: Square) -> [i32; 2] {
    [square.x / 8, square.y / 8]
}

/// Tests horizontal proximity and floor against the last accepted `position`.
fn reachable(position: [f32; 3], square: Square) -> bool {
    let (Ok(x), Ok(y)) = (u16::try_from(square.x), u16::try_from(square.y)) else {
        return false;
    };
    (position[0].floor() - f32::from(x)).abs() <= 1.0
        && (position[1].floor() - f32::from(y)).abs() <= 1.0
        && position[2].floor() == f32::from(square.z)
}

/// Converts a validated equipment `packet` to an immutable ordered envelope.
///
/// # Errors
///
/// Rejects a packet incompatible with the selected actor or transfer phase.
fn encode(packet: Packet<'_>) -> Result<Body, Error> {
    packet.encode().map(Body::from).map_err(|_| Error::Field)
}

/// Describes the requested operation independently of the untrusted envelope.
#[derive(Clone, Copy)]
enum Operation {
    /// Remove one worn garment.
    Unequip,
    /// Place one unworn garment on the specified nearby tile.
    Drop(
        /// Validated destination requested by the actor.
        Square,
    ),
}

/// One request after structural and inventory checks.
struct Proposal {
    /// Owner's current online identity.
    id: OnlineId,
    /// Character whose inventory is checked.
    event: Event,
    /// Validated operation.
    kind: Operation,
    /// Unique instance in the owner's inventory.
    item: ItemId,
    /// Identifier echoed to the requesting client.
    reference: ActionId,
}

/// Stages a complete proposal before sending an acceptance.
impl Proposal {
    /// Checks `body` against the live `actor` in session `from`.
    ///
    /// # Errors
    ///
    /// Rejects a forged actor, unknown instance, wrong equipment state or distant drop.
    fn read(from: SessionId, actor: &Presence, body: &[u8]) -> Result<Self, Error> {
        let id = actor.id;
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Field)?;
        let (kind, reference, item, action) = if body.starts_with(&[0x86, 0, 122]) {
            let request = Unequip::decode(body, id).map_err(|_| Error::Field)?;
            if !inventory.worn(request.item) || inventory.worn_items().count() < 2 {
                return Err(Error::Field);
            }
            (
                Operation::Unequip,
                request.action,
                request.item,
                Action::Unequip {
                    item: request.item,
                    reference: request.action,
                },
            )
        } else {
            let Packet::Transfer {
                action,
                phase: Phase::Request,
                actor: Actor::Primary,
                item,
                from: Container::Inventory(Actor::Primary),
                to: Container::Floor([x, y, z]),
            } = Packet::decode(body, Source::Client).map_err(|_| Error::Field)?
            else {
                return Err(Error::Message);
            };
            let square = Square {
                x,
                y,
                z: i8::try_from(z).map_err(|_| Error::Field)?,
            };
            if !reachable(actor.position, square)
                || inventory.worn(item)
                || inventory.get(item).is_none()
            {
                return Err(Error::Field);
            }
            (
                Operation::Drop(square),
                action,
                item,
                Action::Drop {
                    item,
                    reference: action,
                    square,
                },
            )
        };
        Ok(Self {
            id,
            event: Event {
                session: from,
                action,
            },
            kind,
            item,
            reference,
        })
    }

    /// Builds both phases of the transaction for `inventory` and `store`.
    ///
    /// The chosen `duration` is bounded again after policy edits. The clock
    /// value in `hours` timestamps the optional world insertion.
    ///
    /// # Errors
    ///
    /// Rejects conflicts and invalid state before changing the authoritative data.
    fn stage(
        &self,
        inventory: &Inventory,
        store: &Store,
        duration: Duration,
        hours: f64,
    ) -> Result<(Body, Pending), Error> {
        if !(Duration::from_millis(10)..=Duration::from_secs(30)).contains(&duration)
            || !duration.subsec_nanos().is_multiple_of(1_000_000)
        {
            return Err(Error::Field);
        }
        let millis = i64::try_from(duration.as_millis()).map_err(|_| Error::Length)?;
        let mut next = inventory.clone();
        let mut replies = Vec::new();
        let id = self.id;
        let action = self.reference;
        let item = self.item;
        let (accept, clothing, drop) = match self.kind {
            Operation::Unequip => {
                if !next.set_worn(item, false)? {
                    return Err(Error::Field);
                }
                let accept = encode(Packet::TimedResult {
                    action,
                    player: id,
                    duration: Some(millis),
                })?;
                replies.push(encode(Packet::TimedResult {
                    action,
                    player: id,
                    duration: None,
                })?);
                (accept, Some(Body::from(next.sync(id)?)), None)
            }
            Operation::Drop(square) => {
                let mut count = 0;
                for other in store.pending.values().filter_map(|p| p.drop.as_ref()) {
                    if other.item == item || other.square == square {
                        return Err(Error::Field);
                    }
                    count += 1;
                }
                if store.ids.contains(&item) || store.ids.len() + count >= MAX_WORLD_DROPS {
                    return Err(Error::Field);
                }
                let index = store.chunks.get(&chunk(square)).map_or(0, |entries| {
                    entries.iter().filter(|d| d.square == square).count()
                });
                if index >= MAX_SQUARE_DROPS {
                    return Err(Error::Length);
                }
                let garment = next.take(item)?;
                let body = floor_item(
                    garment.item(),
                    square,
                    i32::try_from(index).map_err(|_| Error::Length)?,
                    [0.5, 0.5, 0.0],
                    hours,
                )?;
                let actor = Actor::Online(id);
                let from = Container::Inventory(actor);
                let to = Container::Floor([square.x, square.y, i32::from(square.z)]);
                let transfer = |phase| {
                    encode(Packet::Transfer {
                        action,
                        phase,
                        actor,
                        item,
                        from,
                        to,
                    })
                };
                let accept = transfer(Phase::Accepted(millis))?;
                replies.push(encode(Packet::Remove { target: from, item })?);
                replies.push(Body::from(body.as_slice()));
                replies.push(transfer(Phase::Done(millis))?);
                (
                    accept,
                    None,
                    Some(Arc::new(FloorDrop {
                        item,
                        square,
                        record: garment.record().to_vec(),
                        body,
                    })),
                )
            }
        };
        let appearance = next.appearance()?;
        Ok((
            accept,
            Pending {
                event: self.event,
                reference: action,
                deadline: Instant::now() + duration,
                next,
                appearance,
                clothing,
                replies,
                drop,
                result: None,
            },
        ))
    }
}
/// Durable item transfers coordinated by the tick.
impl Hub {
    /// Indexes the validated `drops` read before the first tick.
    pub(in crate::udp) fn restore(&mut self, drops: Vec<FloorDrop>) {
        for drop in drops {
            self.items.ids.insert(drop.item);
            self.items
                .chunks
                .entry(chunk(drop.square))
                .or_default()
                .push(Placed {
                    item: drop.item,
                    square: drop.square,
                    body: drop.body.into(),
                });
        }
    }

    /// Schedules visible items from requested `chunks` for `session` once.
    pub(super) fn floor_for(&mut self, session: SessionId, chunks: &[[i16; 2]]) {
        if self.items.chunks.is_empty() {
            return;
        }
        let Some(member) = self.members.get_mut(&session) else {
            return;
        };
        let mut visited = HashSet::with_capacity(chunks.len());
        for [x, y] in chunks {
            let key = [i32::from(*x), i32::from(*y)];
            if !visited.insert(key) {
                continue;
            }
            let Some(entries) = self.items.chunks.get(&key) else {
                continue;
            };
            let radius = f32::from(member.width / 2 + 1);
            if (f32::from(*x) - (member.position[0] / 8.0).floor()).abs() > radius
                || (f32::from(*y) - (member.position[1] / 8.0).floor()).abs() > radius
            {
                continue;
            }
            for entry in entries {
                if member.known_items.insert(entry.item) {
                    self.items
                        .loading
                        .entry(session)
                        .or_default()
                        .push_back(entry.body.clone());
                }
            }
        }
    }

    /// Cancels an unsubmitted operation for `from`, optionally matching `reference`.
    pub(super) fn cancel_item(&mut self, from: SessionId, reference: Option<ActionId>) {
        if reference.is_none() {
            self.items.loading.remove(&from);
        }
        if self
            .items
            .pending
            .get(&from)
            .is_some_and(|p| p.result.is_none() && reference.is_none_or(|id| p.reference == id))
            && let Some(pending) = self.items.pending.remove(&from)
        {
            self.events.emit(Notice::Cancelled(pending.event));
        }
    }

    /// Checks `body` and reserves a single operation for `from`.
    ///
    /// # Errors
    ///
    /// Rejects invalid requests, conflicting operations, invalid policy edits
    /// and exhausted response queues before the change can be applied.
    pub(super) fn item_action(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        if body.starts_with(&[0x86, 0, 121]) {
            let Packet::Cancel(reference) =
                Packet::decode(body, Source::Client).map_err(|_| Error::Field)?
            else {
                return Err(Error::Message);
            };
            self.cancel_item(from, Some(reference));
            return Ok(());
        }
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        if self.items.pending.contains_key(&from) {
            return Err(Error::Field);
        }
        let request = Proposal::read(from, actor, body)?;
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let mut duration = match request.kind {
            Operation::Unequip => Duration::from_secs(1),
            Operation::Drop(_) => Duration::from_millis(10),
        };
        if !self
            .events
            .permits(request.event, Edit::Duration(&mut duration))
        {
            return Ok(());
        }
        let (accept, pending) = request
            .stage(inventory, &self.items, duration, self.items.hours)
            .inspect_err(|_| self.events.emit(Notice::Rejected(request.event)))?;
        if !actor.mailbox.inventory(accept, 1) {
            self.events.emit(Notice::Rejected(request.event));
            return Err(Error::Length);
        }
        self.items.pending.insert(from, pending);
        Ok(())
    }

    /// Advances staged operations using `jobs` for `reset` at active `elapsed` time.
    /// No time is spent scanning players without pending work.
    pub(in crate::udp) fn settle(
        &mut self,
        jobs: &mpsc::Sender<Work>,
        reset: i32,
        elapsed: Duration,
    ) {
        self.items.hours = 9.0 + elapsed.as_secs_f64() * 16.0 / 3600.0;
        let now = Instant::now();
        let mut finished = Vec::new();
        for (&session, pending) in &mut self.items.pending {
            if let Some(result) = &mut pending.result {
                match result.try_recv() {
                    Ok(ok) => finished.push((session, ok)),
                    Err(oneshot::error::TryRecvError::Empty) => {}
                    Err(oneshot::error::TryRecvError::Closed) => finished.push((session, false)),
                }
                continue;
            }
            if now < pending.deadline {
                continue;
            }
            let Some(actor) = self.members.get(&session) else {
                finished.push((session, false));
                continue;
            };
            let Some((player, current)) = &actor.inventory else {
                finished.push((session, false));
                continue;
            };
            if pending
                .drop
                .as_ref()
                .is_some_and(|d| !reachable(actor.position, d.square))
            {
                finished.push((session, false));
                continue;
            }
            let permit = match jobs.try_reserve() {
                Ok(permit) => permit,
                Err(mpsc::error::TrySendError::Full(_)) => continue,
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    finished.push((session, false));
                    continue;
                }
            };
            let (Ok(previous), Ok(next)) = (current.to_character(), pending.next.to_character())
            else {
                finished.push((session, false));
                continue;
            };
            let (reply, result) = oneshot::channel();
            permit.send(Work::Inventory(Job {
                player: *player,
                reset,
                previous,
                next,
                drop: pending.drop.clone(),
                reply,
            }));
            pending.result = Some(result);
        }
        for (session, ok) in finished {
            if let Some(pending) = self.items.pending.remove(&session) {
                self.finish_item(session, pending, ok);
            }
        }
        self.items.loading.retain(|session, queue| {
            let Some(member) = self.members.get(session) else {
                return false;
            };
            for _ in 0..4 {
                let Some(body) = queue.front() else { break };
                if !member.mailbox.inventory(body.clone(), 1) {
                    break;
                }
                queue.pop_front();
            }
            !queue.is_empty()
        });
    }

    /// Publishes `pending` for `session` only if the worker returned `ok`.
    fn finish_item(&mut self, session: SessionId, pending: Pending, ok: bool) {
        if !ok {
            self.events.emit(Notice::Rejected(pending.event));
            if let Some(actor) = self.members.get_mut(&session) {
                // No rejection shape has been verified for these timed actions.
                // Reload the durable inventory instead of acknowledging a failed save.
                actor.changes = None;
            }
            return;
        }
        if let Some(drop) = pending.drop {
            self.items.ids.insert(drop.item);
            let body = Body::from(drop.body.as_slice());
            self.items
                .chunks
                .entry(chunk(drop.square))
                .or_default()
                .push(Placed {
                    item: drop.item,
                    square: drop.square,
                    body: body.clone(),
                });
            let mut observers: Vec<_> = self.index.observers(session).collect();
            if !self.members.contains_key(&session) {
                // The worker can commit after departure. Use a single bounded
                // area check in this case, since the subject has left the index.
                observers.extend(self.members.keys().copied());
            }
            for observer in observers {
                if let Some(member) = self.members.get_mut(&observer)
                    && (f64::from(member.position[0]) - f64::from(drop.square.x)).abs()
                        < f64::from(member.width) * 4.0
                    && (f64::from(member.position[1]) - f64::from(drop.square.y)).abs()
                        < f64::from(member.width) * 4.0
                    && member.known_items.insert(drop.item)
                {
                    self.items
                        .loading
                        .entry(observer)
                        .or_default()
                        .push_back(body.clone());
                }
            }
            if let Some(owner) = self.members.get_mut(&session) {
                owner.known_items.insert(drop.item);
            }
        }
        if let Some(actor) = self.members.get_mut(&session)
            && let Some((_, inventory)) = &mut actor.inventory
        {
            *inventory = pending.next;
            actor.appearance = pending.appearance;
            actor.intro = None;
            let id = actor.id;
            let mut delivered = true;
            if let Some(clothing) = &pending.clothing {
                delivered &= actor.mailbox.inventory(clothing.clone(), 0);
            }
            for body in pending.replies {
                delivered &= actor.mailbox.inventory(body, 1);
            }
            if !delivered {
                actor.changes = None;
            }
            if let Some(body) = pending.clothing {
                self.nearby(session, id, body.to_vec(), Mode::Ordered(Channel(0)));
            }
        }
        self.events.emit(Notice::Applied(pending.event));
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/udp/replication/items.rs"]
mod tests;
