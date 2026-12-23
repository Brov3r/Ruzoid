//! Replicate visible survivors from the tick owner to individual UDP sessions.
//!
//! The tick publishes one shared update per moving player. A slow observer
//! coalesces movement independently of lifecycle messages and other observers.

use super::game::Game;
pub(super) mod items;
mod services;
use net::{Mode, ReceiptId, Session, SessionError};
use protocol::{
    connected::{Appearance, BareHandsId, OnlineId, RemotePlayer},
    movement::{Motion, player_timeout},
    raknet::Channel,
};
/// Shared fixed-window limiter for transport admission and tick-side validation.
pub(super) use services::Rate;
/// Durable faction snapshots and work requests shared with the database owner.
pub(super) use services::factions;
use services::{Delivery, Mailbox};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{mpsc, watch},
    time::Instant,
};
use world::{
    simulation::SessionId,
    visibility::{Change, Index},
};

/// Maximum new messages offered to one session per network timer pass.
const BUDGET: usize = 8;
/// Keep room in the transport window for map and clock replies.
const WINDOW: usize = 20;
/// The client expires a remote player after five seconds without movement.
const EXPIRY: Duration = Duration::from_secs(5);

/// A reference to a single immutable, game-framed payload.
type Body = Arc<[u8]>;

/// Public state belonging to one confirmed world member.
pub(super) struct Presence {
    /// Ownership and server-issued inventory, available after publication.
    pub(super) inventory: Option<(world::simulation::PlayerId, protocol::character::Inventory)>,
    /// Last committed or policy-vetoed timed and transfer references, independently.
    completed: [Option<protocol::equipment::ActionId>; 2],
    /// Durable floor instances already announced to this generation.
    known_items: std::collections::HashSet<protocol::equipment::ItemId>,
    /// Player services scoped to the current membership generation.
    mailbox: Mailbox,
    /// Online identity assigned by the server.
    id: OnlineId,
    /// Authenticated spelling shown by the receiving client.
    username: Box<str>,
    /// Negotiated view in chunks.
    width: u8,
    /// Public visuals and experience extracted from a validated save.
    appearance: Appearance,
    /// Latest world-approved position in tiles.
    position: [f32; 3],
    /// Introduction shared by observers until the next position change.
    intro: Option<Body>,
    /// Latest public hand state shared by active and returning observers.
    hands: watch::Sender<Option<Body>>,
    /// Latest accepted animation, including stationary reports.
    motion: watch::Sender<Option<Body>>,
    /// Directed visibility changes, closed on observer overload.
    changes: Option<mpsc::Sender<Event>>,
}

/// Constructs the two endpoints without sharing mutable world state.
impl Presence {
    /// Pairs the tick's presence with a new UDP viewer.
    ///
    /// The server supplies `id`, `username`, grid `width` and `appearance`.
    /// The first authoritative position is installed during admission.
    ///
    /// # Panics
    ///
    /// Requires a positive `capacity` from the bounded membership channel.
    pub(super) fn pair(
        id: OnlineId,
        username: &str,
        width: u8,
        appearance: Appearance,
        capacity: usize,
    ) -> (Self, Viewer) {
        let (changes, rx) = mpsc::channel(capacity);
        let (mailbox, delivery) = Mailbox::pair();
        let presence = Self {
            inventory: None,
            completed: [None; 2],
            known_items: Default::default(),
            mailbox,
            id,
            username: username.into(),
            width,
            appearance,
            position: [0.0; 3],
            intro: None,
            hands: watch::Sender::new(None),
            motion: watch::Sender::new(None),
            changes: Some(changes),
        };
        (
            presence,
            Viewer {
                delivery,
                changes: rx,
                tracks: HashMap::new(),
                order: VecDeque::new(),
            },
        )
    }

    /// Shares a fresh introduction and a cursor for `session`'s current animation.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid server-assigned identity or position.
    fn show(&mut self, session: SessionId) -> Result<Feed, protocol::login::Error> {
        if self.intro.is_none() {
            let body = RemotePlayer {
                online_id: self.id,
                bare_hands: BareHandsId(-2 - i32::from(self.id.0)),
                position: self.position,
                username: &self.username,
                hours_survived: 0.0,
                appearance: &self.appearance,
            }
            .encode()?;
            self.intro = Some(body.into());
        }
        if self.hands.borrow().is_none()
            && let Some((_, inventory)) = &self.inventory
            && inventory.hand_ids() != [None; 2]
        {
            self.hands
                .send_replace(Some(inventory.sync_public_hands(self.id)?.into()));
        }
        let mut hands = self.hands.subscribe();
        hands.mark_changed();
        let mut motion = self.motion.subscribe();
        motion.mark_changed();
        Ok(Feed {
            session,
            intro: self.intro.clone(),
            hands,
            motion,
            hidden: None,
            requested: false,
        })
    }
}

/// Single-owner spatial membership for the current generation of each peer.
#[derive(Default)]
pub(super) struct Hub {
    /// World-scoped group reservations, committed snapshots and late join cursors.
    pub(super) factions: factions::Directory,
    /// Pending actions and the active world's floor index.
    items: items::Store,
    /// Registration completes before the simulation starts.
    pub(super) events: Arc<crate::events::EventManager>,
    /// Monotone private channel counter. IDs 0 through 5 are reserved.
    next_private: i32,
    /// Spatial query engine operating only on accepted positions.
    index: Index,
    /// Confirmed survivors, keyed independently of reusable wire IDs.
    members: HashMap<SessionId, Presence>,
}

/// Applies visibility transitions only when a directed relationship changes.
impl Hub {
    /// Publishes `presence` for `session` at the admitted `position`.
    pub(super) fn enter(&mut self, session: SessionId, position: [f32; 3], mut presence: Presence) {
        let width = presence.width;
        presence.position = position;
        self.members.insert(session, presence);
        self.factions.subscribe(session);
        self.visible_floor(session, None);
        let changes = self.index.upsert(session, position, width);
        self.notify(changes);
        self.events.emit(crate::events::Notice::Joined(session));
    }

    /// Stores one approved `sample` for `session`, even when only facing changed.
    pub(super) fn update(&mut self, session: SessionId, sample: Motion) {
        let Some(member) = self.members.get_mut(&session) else {
            return;
        };
        let position = sample.position();
        let body = match sample.encode(member.id) {
            Ok(body) => body,
            Err(error) => {
                tracing::error!(%error,"failed to encode accepted motion");
                member.changes = None;
                return;
            }
        };
        member.motion.send_replace(Some(Body::from(body)));
        if member.position != position {
            let previous = std::mem::replace(&mut member.position, position);
            member.intro = None;
            let changes = self.index.upsert(session, position, member.width);
            self.visible_floor(session, Some(previous));
            self.revisit_stations(session);
            self.notify(changes);
        }
    }

    /// Removes `session` and closes its motion source for every former observer.
    pub(super) fn leave(&mut self, session: SessionId) {
        self.cancel_item(session, None);
        self.factions.depart(session, &self.events);
        self.index.remove(session);
        if let Some(person) = self.members.remove(&session) {
            for (id, other) in person.mailbox.private {
                if let Some(peer) = self.members.get_mut(&other) {
                    peer.mailbox.private.remove(&id);
                }
            }
            self.events.emit(crate::events::Notice::Left(session));
        }
    }

    /// Rechecks the current range of `observer` before disclosing `subject`.
    pub(super) fn refresh(&mut self, observer: SessionId, subject: SessionId) {
        if self.index.visible(observer, subject) {
            self.notify(vec![Change {
                observer,
                subject,
                visible: true,
            }]);
        }
    }

    /// Applies `changes` to interested observers without waiting on the socket.
    ///
    /// A full control mailbox retires only that viewer. Dropping lifecycle
    /// events silently would leave its client with stale survivor identities.
    fn notify(&mut self, changes: Vec<Change>) {
        for Change {
            observer,
            subject,
            visible,
        } in changes
        {
            let Some(member) = self.members.get_mut(&subject) else {
                continue;
            };
            let id = member.id;
            let feed = if visible {
                match member.show(subject) {
                    Ok(feed) => Some(feed),
                    Err(error) => {
                        tracing::error!(%error,"failed to introduce confirmed survivor");
                        member.changes = None;
                        continue;
                    }
                }
            } else {
                None
            };
            if let Some(viewer) = self.members.get_mut(&observer)
                && let Some(tx) = &viewer.changes
                && let Err(error) = tx.try_send(Event { id, feed })
            {
                tracing::debug!(%error,"closing unavailable observer mailbox");
                viewer.changes = None;
            }
        }
    }
}

/// Interest change for a single reusable online ID.
struct Event {
    /// Wire identity used by the observer.
    id: OnlineId,
    /// New subscription on entry, absent on leaving the view.
    feed: Option<Feed>,
}

/// Read-only subscription to one survivor generation.
struct Feed {
    /// Distinguishes two successive owners of the same online ID.
    session: SessionId,
    /// Introduction to send before the first movement.
    intro: Option<Body>,
    /// Latest public hand projection, consumed after introduction delivery.
    hands: watch::Receiver<Option<Body>>,
    /// Independent cursor on the shared latest motion.
    motion: watch::Receiver<Option<Body>>,
    /// Last possible client expiry after the survivor leaves range.
    hidden: Option<Instant>,
    /// At most one outstanding appearance request for this generation.
    requested: bool,
}

/// Delivery state for a wire ID that can be reused after a disconnect.
#[derive(Default)]
struct Track {
    /// Current interest, which may change while a prior message is pending.
    feed: Option<Feed>,
    /// Generation introduced to this client and awaiting eventual removal.
    shown: Option<SessionId>,
    /// Cross-channel barrier for this ID only.
    pending: bool,
    /// Earliest permitted repeat request for this online ID.
    retry: Option<Instant>,
}

/// Maintains delivery order across independent ordered and unordered messages.
impl Track {
    /// Returns the next payload and transport mode for `id` at `now`, if ready.
    ///
    /// A closed watch signals a true departure. Range loss only stops updates.
    /// No replacement can overtake its predecessor's reliable timeout.
    ///
    /// # Errors
    ///
    /// Rejects an invalid online ID before emitting a timeout.
    fn next(&mut self, id: OnlineId, now: Instant) -> Result<Option<(Body, Mode)>, SessionError> {
        if self.pending {
            return Ok(None);
        }
        if let Some(feed) = &self.feed {
            if feed.motion.has_changed().is_err() {
                self.feed = None;
            } else if feed.hidden.is_some_and(|deadline| now >= deadline) {
                self.feed = None;
                self.shown = None;
            }
        }
        if self.shown.is_some() && self.shown != self.feed.as_ref().map(|feed| feed.session) {
            self.shown = None;
            let body = player_timeout(id).map_err(|_| SessionError::Mismatch)?;
            return Ok(Some((Body::from(body), Mode::Reliable)));
        }
        let Some(feed) = &mut self.feed else {
            return Ok(None);
        };
        if feed.hidden.is_some() {
            return Ok(None);
        }
        if let Some(intro) = feed.intro.take() {
            self.shown = Some(feed.session);
            return Ok(Some((intro, Mode::Ordered(Channel(0)))));
        }
        if matches!(feed.hands.has_changed(), Ok(true))
            && let Some(body) = feed.hands.borrow_and_update().clone()
        {
            return Ok(Some((body, Mode::Ordered(Channel(0)))));
        }
        if matches!(feed.motion.has_changed(), Ok(true)) {
            let body = feed.motion.borrow_and_update().clone();
            return Ok(body.map(|b| (b, Mode::Ordered(Channel(5)))));
        }
        Ok(None)
    }
}

/// Network-side subscriptions and a fair cursor over visible neighbors.
pub(super) struct Viewer {
    /// Independent delivery budget for transient presentation and social events.
    delivery: Delivery,
    /// Bounded stream of entry and range changes from the world.
    changes: mpsc::Receiver<Event>,
    /// At most one track per server-issued online ID.
    tracks: HashMap<OnlineId, Track>,
    /// Each active track occurs exactly once in polling order.
    order: VecDeque<OnlineId>,
}

/// Consumes the endpoint without ever holding a watch borrow across I/O.
impl Viewer {
    /// Coalesces requests for `id` without creating tracks for unknown players.
    pub(super) fn request(&mut self, id: OnlineId) {
        if let Some(feed) = self
            .tracks
            .get_mut(&id)
            .and_then(|track| track.feed.as_mut())
            && feed.hidden.is_none()
            && feed.intro.is_none()
        {
            feed.requested = true;
        }
    }

    /// Applies a bounded batch of interest transitions at `now`.
    ///
    /// # Errors
    ///
    /// Reports a world shutdown or an overloaded lifecycle queue.
    fn refresh(&mut self, now: Instant) -> Result<(), SessionError> {
        for _ in 0..self.changes.max_capacity() {
            match self.changes.try_recv() {
                Ok(Event {
                    id,
                    feed: Some(feed),
                }) => {
                    let track = self.tracks.entry(id).or_insert_with(|| {
                        self.order.push_back(id);
                        Track::default()
                    });
                    track.feed = Some(feed);
                }
                Ok(Event { id, feed: None }) => {
                    if let Some(feed) = self
                        .tracks
                        .get_mut(&id)
                        .and_then(|track| track.feed.as_mut())
                    {
                        feed.hidden = Some(now + EXPIRY);
                    }
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return Err(SessionError::Limit),
            }
        }
        Ok(())
    }

    /// Releases the per-survivor barrier for a delivered `receipt`.
    ///
    /// # Errors
    ///
    /// Rejects receipts that cannot identify an outstanding track.
    fn acknowledge(&mut self, receipt: ReceiptId) -> Result<(), SessionError> {
        let id = receipt
            .0
            .checked_sub(2)
            .and_then(|n| i16::try_from(n).ok())
            .ok_or(SessionError::Unexpected)?;
        let track = self
            .tracks
            .get_mut(&OnlineId(id))
            .filter(|track| track.pending)
            .ok_or(SessionError::Unexpected)?;
        track.pending = false;
        Ok(())
    }

    /// Polls ready neighbors once, appending UDP datagrams for `session` to `out`.
    ///
    /// Resolves one queued appearance request for `observer` via `game` per pass.
    ///
    /// # Errors
    ///
    /// Rejects failed delivery, an unavailable tick owner or a transport error.
    pub(super) fn poll(
        &mut self,
        game: &Game,
        observer: SessionId,
        session: &mut Session,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<(), SessionError> {
        let now = Instant::now();
        for receipt in session.take_receipts() {
            if !receipt.delivered {
                return Err(SessionError::Timeout);
            }
            self.acknowledge(receipt.id)?;
        }
        self.refresh(now)?;
        // Guarantee service progress even while every neighbor is moving.
        let mut budget = BUDGET - self.delivery.poll(&self.tracks, session, out, 2)?;
        let mut requested = false;
        for _ in 0..self.order.len() {
            if budget == 0 || session.pending_count() >= WINDOW {
                break;
            }
            let Some(id) = self.order.pop_front() else {
                break;
            };
            let track = self.tracks.get_mut(&id).ok_or(SessionError::Unexpected)?;
            if !requested
                && let Some(feed) = &mut track.feed
                && feed.requested
                && feed.hidden.is_none()
                && track.retry.is_none_or(|deadline| now >= deadline)
                && game.refresh(observer, feed.session)?
            {
                feed.requested = false;
                track.retry = Some(now + Duration::from_secs(1));
                requested = true;
            }
            if let Some((body, mode)) = track.next(id, now)? {
                // Receipt 1 belongs to the initial local ConnectedPlayer.
                let receipt =
                    ReceiptId(u64::try_from(id.0).map_err(|_| SessionError::Mismatch)? + 2);
                out.extend(session.send_with(&body, mode, Some(receipt))?);
                if body.starts_with(&[0x86, 0, 7]) {
                    let role =
                        protocol::services::user_role(id).map_err(|_| SessionError::Mismatch)?;
                    out.extend(session.send(&role, Some(Channel(0)))?);
                }
                track.pending = true;
                budget -= 1;
            }
            if track.pending || track.feed.is_some() {
                self.order.push_back(id);
            } else {
                self.tracks.remove(&id);
            }
        }
        self.delivery.poll(&self.tracks, session, out, budget)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/udp/replication.rs"]
mod tests;
