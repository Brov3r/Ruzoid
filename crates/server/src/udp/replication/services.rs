//! Session-scoped chat, roster and short-lived visual events.
//!
//! The tick keeps channel membership and consent. The transport publishes
//! only a latency sample and never holds a reference to a world object.

mod activities;
pub(in crate::udp) mod authors;
pub(super) mod broadcast;
mod commands;
pub(in crate::udp) mod factions;
mod grid;
mod hotbar;
mod markers;
pub(in crate::udp) mod receivers;
pub(super) mod safety;
pub(in crate::udp) mod sedan;
mod status;
mod survivors;
pub(in crate::udp) mod symbols;
pub(in crate::udp) mod trading;
mod vehicles;
pub(in crate::udp) mod windows;

use super::{Body, Hub, Presence, Track, WINDOW};
use crate::events::{Action, Edit, Event, Notice as Outcome};
use net::{Mode, Session, SessionError};
use protocol::{
    connected::OnlineId,
    cooperative::Medical,
    environment::{ChunkObjectStateRequest, PlayWorldSound, Shout, SyncPuddles},
    login::Error,
    raknet::Channel,
    reference::{self, Direction, Value},
    services::{Clock, Player, Query, Sound, roster},
    social::{self, ChatId, Kind, Request},
    state::Transition,
};
use std::{
    collections::HashMap,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicI16, Ordering},
    },
    time::Duration,
};
use tokio::{sync::mpsc, time::Instant};
use world::simulation::SessionId;

/// Shared main tab activation used after every private membership pair.
static MAIN_TAB: LazyLock<Body> = LazyLock::new(|| {
    let [_, _, active, _] = protocol::welcome::messages();
    active.into()
});

/// Optional output, independent of lifecycle receipts.
struct Notice {
    /// Shared wire body, built once per fan-out.
    body: Body,
    /// Required delivery mode for this packet.
    mode: Mode,
    /// Delivery depends on this exact introduced player generation, if any.
    subject: Option<(OnlineId, SessionId)>,
}

/// One short window per independent class of client work.
#[derive(Default)]
pub(in crate::udp) struct Rate {
    /// Time at which a fresh allowance starts.
    until: Option<Instant>,
    /// Messages already accepted in the current second.
    used: u8,
}

/// Limits expensive fan-out before allocating a response.
impl Rate {
    /// Consumes one of `limit` permits or returns false while exhausted.
    pub(in crate::udp) fn admit(&mut self, limit: u8) -> bool {
        let now = Instant::now();
        if self.until.is_none_or(|end| now >= end) {
            self.until = Some(now + Duration::from_secs(1));
            self.used = 0;
        }
        if self.used >= limit {
            return false;
        }
        self.used += 1;
        true
    }
}

/// Social and transient state owned by the simulation tick.
pub(super) struct Mailbox {
    /// Output queue with an independent, finite allocation.
    tx: mpsc::Sender<Notice>,
    /// Co-located effects cannot consume the service queue.
    effects_tx: mpsc::Sender<Notice>,
    /// Latest measured round trip time in milliseconds.
    ping: Arc<AtomicI16>,
    /// Peer membership by server-issued conversation ID.
    pub(super) private: HashMap<ChatId, SessionId>,
    /// Faction channel authorized by a committed membership.
    faction: Option<ChatId>,
    /// Last accepted tag and PvP preferences for the current membership.
    pub(super) faction_settings: Option<[bool; 2]>,
    /// Suppress strafe estimates once this player has entered an aiming stance.
    pub(super) aimed: bool,
    /// Current speech RGB for remote introductions.
    pub(super) speech: [f32; 3],
    /// Reusable private status projections tied to the owner's current character.
    status: Option<status::Cache>,
    /// Faction requests have their own budget independent of chat.
    founders: Rate,
    /// Recipient generation and deadline of the current outgoing trade invitation.
    trade: Option<(SessionId, Instant)>,
    /// Bilateral deal tied to the accepted generation.
    deal: Option<trading::Offer>,
    /// Independent per-generation limit for trading requests and withdrawals.
    trades: Rate,
    /// At most one outstanding medical invitation from a session, with expiry.
    invitation: Option<(SessionId, Instant)>,
    /// One unspent inspection granted to this requester by a subject generation.
    consent: Option<(SessionId, Instant)>,
    /// Separate per-second limit for health inspection controls.
    inspections: Rate,
    /// Separate per-second limit for public perk refresh requests.
    perks: Rate,
    /// Bounds collision and miss reports separately from actual visual effects.
    shoves: Rate,
    /// Bounds button spam independently of the two-second transition.
    safety: Rate,
    /// Bound marker requests independently of the player list.
    marker_requests: Rate,
    /// Independent per-second allowance for roster generation.
    lists: Rate,
    /// Per-second allowance for text, whispers and invitations.
    messages: Rate,
    /// Per-second allowance for visual and audio events.
    effects: Rate,
    /// Tighter per-second limit for standalone cues without a known world object.
    tile_sounds: Rate,
    /// At most one authenticated shout cue per second.
    shouts: Rate,
    /// Noise cannot trigger gameplay independently of its player-attached cue.
    pending_shout: Option<(Shout, Instant)>,
    /// Separate limit on proposed carton label changes.
    labels: Rate,
    /// Separate allowance for the two halves of a window change.
    windows: Rate,
    /// Private queries for at most two vehicle IDs per message.
    vehicles: Rate,
    /// Rapid light and horn edges share a budget independent of seat and engine actions.
    signals: Rate,
    /// Whether this generation has received its initial map of towing constraints.
    towing_sent: bool,
    /// Bounds private authority corrections independently of driving reports.
    collisions: Rate,
    /// Four-wheel driver reports have a separate high-frequency budget.
    driving: Rate,
    /// Separate limit on chunk lookups to protect the shared simulation.
    chunks: Rate,
    /// Bounds stationary lookups and first disclosures per generation.
    containers: Rate,
    /// Separate limit on staging inventory snapshots. Cancellation is always allowed.
    items: Rate,
    /// Limit private corrections independently of timed actions.
    hands: Rate,
    /// Bounds model resets on other clients independently of hand reports.
    appearance: Rate,
    /// Bounds paired clothing corrections from either client layer report.
    layers: Rate,
    /// Bounds hotbar checks independently of direct clothing reports.
    hotbar: hotbar::Reports,
    /// Independent budget for private refusals after failed item requests.
    refusals: Rate,
}

/// Per-session bounded receiver and the latest network latency.
pub(super) struct Delivery {
    /// Transient output from the simulation owner.
    rx: mpsc::Receiver<Notice>,
    /// Lower priority audio, animation and radio events.
    effects_rx: mpsc::Receiver<Notice>,
    /// Milliseconds shared independently of any mutable simulation state.
    ping: Arc<AtomicI16>,
}

/// Keep transient congestion independent of entry, position and departure.
impl Mailbox {
    /// Creates separate simulation and network endpoints for one session.
    pub(super) fn pair() -> (Self, Delivery) {
        let (tx, rx) = mpsc::channel(32);
        let (effects_tx, effects_rx) = mpsc::channel(32);
        let ping = Arc::new(AtomicI16::new(0));
        (
            Self {
                tx,
                effects_tx,
                ping: ping.clone(),
                private: HashMap::new(),
                faction: None,
                faction_settings: None,
                aimed: false,
                speech: [1.0; 3],
                status: None,
                founders: Rate::default(),
                trade: None,
                deal: None,
                trades: Rate::default(),
                invitation: None,
                consent: None,
                inspections: Rate::default(),
                perks: Rate::default(),
                shoves: Rate::default(),
                safety: Rate::default(),
                lists: Rate::default(),
                marker_requests: Rate::default(),
                messages: Rate::default(),
                effects: Rate::default(),
                tile_sounds: Rate::default(),
                shouts: Rate::default(),
                pending_shout: None,
                labels: Rate::default(),
                windows: Rate::default(),
                vehicles: Rate::default(),
                signals: Rate::default(),
                towing_sent: false,
                collisions: Rate::default(),
                driving: Rate::default(),
                chunks: Rate::default(),
                containers: Rate::default(),
                items: Rate::default(),
                hands: Rate::default(),
                appearance: Rate::default(),
                layers: Rate::default(),
                hotbar: hotbar::Reports::default(),
                refusals: Rate::default(),
            },
            Delivery {
                rx,
                effects_rx,
                ping,
            },
        )
    }

    /// Enqueues `body` with `mode` and an optional `subject` generation check.
    fn send(&self, body: Body, mode: Mode, subject: Option<(OnlineId, SessionId)>) {
        let queue = if matches!(
            &*body,
            [
                0x86,
                0,
                16 | 71 | 72 | 87 | 94 | 177 | 180 | 183 | 184 | 209 | 210,
                ..
            ] | [0x86, 1, 41, ..]
        ) {
            &self.effects_tx
        } else {
            &self.tx
        };
        if let Err(error) = queue.try_send(Notice {
            body,
            mode,
            subject,
        }) {
            tracing::trace!(%error,"skipped transient event for unavailable observer");
        }
    }

    /// Bounds refusals generated by timed and transfer requests per second.
    pub(super) fn admit_refusal(&mut self) -> bool {
        self.refusals.admit(4)
    }

    /// Queues a reliable private `body` on this session only.
    ///
    /// # Errors
    ///
    /// Returns an error when the session is closed or the queue is full.
    pub(super) fn private_reply(&self, body: Body) -> Result<(), Error> {
        self.tx
            .try_send(Notice {
                body,
                mode: Mode::Reliable,
                subject: None,
            })
            .map_err(|_| Error::Length)
    }

    /// Answers a named global table query in `body` with the server's empty registry.
    ///
    /// # Errors
    ///
    /// Rejects malformed or oversized tags and unavailable private delivery.
    fn global_table(&self, body: &[u8]) -> Result<(), Error> {
        if body.len() > 261 {
            return Err(Error::Length);
        }
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let [Value::Utf(tag)] = fields.as_slice() else {
            return Err(Error::Message);
        };
        if tag.is_empty() || tag.chars().any(char::is_control) {
            return Err(Error::Field);
        }
        let response = reference::encode(
            147,
            Direction::Server,
            &[Value::Utf(tag), Value::Bool(false)],
        )
        .map_err(|_| Error::Field)?;
        self.private_reply(response.into())
    }

    /// Sends a private departure for a revoked `chat` of the given `kind`.
    ///
    /// # Errors
    ///
    /// Rejects permanent channels, invalid encodings and unavailable delivery.
    /// The caller has already removed the server grant.
    pub(super) fn leave_chat(&self, chat: ChatId, kind: Kind) -> Result<(), Error> {
        let code = match kind {
            Kind::Whisper => 1,
            Kind::Faction => 4,
            _ => return Err(Error::Field),
        };
        let body = reference::encode(
            271,
            Direction::Server,
            &[Value::I32(chat.0), Value::I32(code)],
        )
        .map_err(|_| Error::Field)?;
        self.private_reply(body.into())
    }

    /// Attempts ordered delivery of a committed inventory `body`.
    ///
    /// Returns false when this observer must reload its authoritative state.
    pub(super) fn inventory(&self, body: Body, channel: u8) -> bool {
        self.tx
            .try_send(Notice {
                body,
                mode: Mode::Ordered(Channel(channel)),
                subject: None,
            })
            .is_ok()
    }

    /// Releases the private `messages` for one treatment if the whole batch fits.
    ///
    /// The single tick owns the sender. A closed receiver still forces a reload.
    pub(super) fn treatment(&self, messages: Vec<(u8, Body)>) -> bool {
        self.tx.capacity() >= messages.len()
            && messages
                .into_iter()
                .all(|(channel, body)| self.inventory(body, channel))
    }

    /// Queues a private layer correction for `inventory` on player `id`.
    ///
    /// Reserve both slots before encoding either message. The owner sees
    /// clothing before its condition data even during queue pressure.
    ///
    /// # Errors
    ///
    /// Rejects unavailable capacity or invalid projections without sending a prefix.
    pub(super) fn restore_layers(
        &self,
        inventory: &protocol::character::Inventory,
        id: OnlineId,
    ) -> Result<(), Error> {
        let permits = self.tx.try_reserve_many(2).map_err(|_| Error::Length)?;
        let bodies = [inventory.sync_clothing(id)?, inventory.sync_visuals(id)?];
        for (permit, body) in permits.zip(bodies) {
            permit.send(Notice {
                body: body.into(),
                mode: Mode::Ordered(Channel(0)),
                subject: None,
            });
        }
        Ok(())
    }

    /// Resolves `id` against public or private membership only.
    fn kind(&self, id: ChatId) -> Option<Kind> {
        match id.0 {
            0 => Some(Kind::General),
            1 => Some(Kind::Say),
            2 => Some(Kind::Shout),
            _ if self.faction == Some(id) => Some(Kind::Faction),
            _ => self.private.contains_key(&id).then_some(Kind::Whisper),
        }
    }
}

/// Filters obsolete announcements before allocating datagrams.
impl Delivery {
    /// Updates the measured ping for `session`, checks `tracks` for current
    /// ownership and appends up to `budget` ready messages to `out`.
    /// Returns the number of messages emitted.
    ///
    /// # Errors
    ///
    /// Propagates transport errors after any earlier messages in this batch.
    pub(super) fn poll(
        &mut self,
        tracks: &HashMap<OnlineId, Track>,
        session: &mut Session,
        out: &mut Vec<Vec<u8>>,
        budget: usize,
    ) -> Result<usize, SessionError> {
        let mut sent = 0;
        if let Some(duration) = session.rtt() {
            let ms = i16::try_from(duration.as_millis()).unwrap_or(i16::MAX);
            self.ping.store(ms, Ordering::Relaxed);
        }
        for _ in 0..budget {
            if session.pending_count() >= WINDOW {
                break;
            }
            let Ok(event) = self.rx.try_recv().or_else(|_| self.effects_rx.try_recv()) else {
                break;
            };
            if let Some((id, generation)) = event.subject
                && !tracks.get(&id).is_some_and(|track| {
                    track.shown == Some(generation)
                        && track.feed.as_ref().is_some_and(|feed| {
                            feed.session == generation
                                && feed.hidden.is_none()
                                && feed.motion.has_changed().is_ok()
                        })
                })
            {
                continue;
            }
            if !crate::udp::packets::server(&event.body) {
                return Err(SessionError::Unexpected);
            }
            out.extend(session.send_with(&event.body, event.mode, None)?);
            sent += 1;
        }
        Ok(sent)
    }
}

/// Computes horizontal tile distance squared between `a` and `b`.
fn distance(a: &Presence, b: &Presence) -> f32 {
    (a.position[0] - b.position[0]).powi(2) + (a.position[1] - b.position[1]).powi(2)
}

/// Checks transient combat reports against this generation's admitted survivor.
impl Presence {
    /// Validates a collision check or square miss in `body` without authorizing effects.
    ///
    /// # Errors
    ///
    /// Rejects missing ownership, an occupied primary hand, unsupported reports
    /// and squares outside the same floor or compensated relevance radius.
    fn shove_report(&self, body: &[u8]) -> Result<(), Error> {
        let (_, inventory) = self.inventory.as_ref().ok_or(Error::Index)?;
        if matches!(inventory.hand_ids(), [Some(_), _]) {
            return Err(Error::Field);
        }
        let square = protocol::reference::empty_shove(body, self.id, super::bare_hands(self.id))
            .map_err(|_| Error::Field)?;
        if let Some([x, y, z]) = square {
            let [ax, ay, az] = self.position;
            let radius = f32::from(self.width / 2 + 2) * 8.0 * 1.2;
            if !(0.0..65536.0).contains(&x)
                || !(0.0..65536.0).contains(&y)
                || z != az.floor()
                || (x - ax).powi(2) + (y - ay).powi(2) > radius.powi(2)
            {
                return Err(Error::Field);
            }
        }
        tracing::trace!(
            online_id = self.id.0,
            miss = square.is_some(),
            "validated shove report"
        );
        Ok(())
    }
}

/// Limits playback to recorded cues with no arbitrary asset lookup.
fn allowed(sound: Sound<'_>) -> bool {
    let cue = sound.cue;
    if matches!(
        cue,
        "CloseBag"
            | "EquipBackpackSmall"
            | "PutItemInBag"
            | "OpenBag"
            | "ChestMetalOpen"
            | "ChestMetalClose"
            | "CardboardLargeOpen"
            | "CardboardClose"
    ) {
        return sound.stop.is_none() && !sound.material;
    }
    matches!(
        cue,
        "AttackShove"
            | "AttackStomp"
            | "BareHandsHit"
            | "CloseMagazine"
            | "CurtainShadeClose"
            | "DoorWoodMediumOpen"
            | "DoorWoodSmallOpen"
            | "DoorWoodSmallTransferItem"
            | "DrawerWoodTransferItem"
            | "DrinkingFromTap"
            | "Eating"
            | "FirstAidApplyBandage"
            | "OpenMagazine"
            | "PageFlipMagazine"
            | "PenBreak"
            | "PenEquip"
            | "PenSwing"
            | "PutItemInFridge"
            | "RummageInInventory"
            | "StoreItemPlayerInventory"
            | "StoveDoorOpen"
    )
}

/// Dispatch after the local player acknowledgment and admission to the hub.
impl Hub {
    /// Sends the shared clock and dry puddle state for `elapsed` active world time.
    pub(in crate::udp) fn clock(&self, elapsed: Duration) {
        let time = match crate::udp::entry::clock(elapsed, 0, 0) {
            Ok(time) => time,
            Err(error) => {
                tracing::error!(?error, "world time outside supported calendar");
                return;
            }
        };
        let clock = Clock {
            hour: time.hour,
            nights: time.nights_survived,
        };
        match clock.encode() {
            Ok(body) => self.broadcast_world(body.into()),
            Err(error) => tracing::error!(%error,"unable to encode world clock"),
        }
        self.broadcast_world(Body::from(SyncPuddles.encode().as_slice()));
    }

    /// Refreshes the lighting for world `reset` at active time `elapsed`.
    pub(in crate::udp) fn climate(&self, elapsed: Duration, reset: i32) {
        let Ok(time) = crate::udp::entry::clock(elapsed, 0, 0) else {
            tracing::error!("world time outside supported calendar");
            return;
        };
        match crate::udp::entry::climate(&time, reset).encode() {
            Ok(body) => self.broadcast_world(body.into()),
            Err(error) => tracing::error!(?error, "unable to encode world climate"),
        }
    }

    /// Queues a single encoded world update `body` for every published session.
    fn broadcast_world(&self, body: Body) {
        for member in self.members.values() {
            member.mailbox.send(body.clone(), Mode::Reliable, None);
        }
    }

    /// Handles one bounded request `body` for confirmed session `from`.
    ///
    /// # Errors
    ///
    /// Rejects expired generations, invalid packets, unavailable channels,
    /// unauthorized senders and data outside the supported forms.
    pub(in crate::udp) fn dispatch(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let actor = self.members.get_mut(&from).ok_or(Error::Index)?;
        let id = actor.id;
        match body {
            [0x86, 0, 8, ..]
                if actor.mailbox.admit_refusal()
                    && actor.inventory.is_some()
                    && actor.changes.is_some() =>
            {
                let denial =
                    protocol::cooperative::occupied_reply(body).map_err(|_| Error::Field)?;
                actor.mailbox.private_reply(denial.into())?;
            }
            [0x86, 0, 33, ..] if actor.mailbox.items.admit(16) => self.drop_held(from, body)?,
            [0x86, 0, 38, ..] if actor.mailbox.lists.admit(4) => {
                self.author_visibility(from, body)?
            }
            [0x86, 0, 119, ..] if actor.mailbox.lists.admit(4) => self.change_symbol(from, body)?,
            [0x86, 0, 68, ..] if actor.mailbox.vehicles.admit(8) => {
                self.vehicle_request(from, body)?
            }
            [0x86, 0, 77, ..] if actor.mailbox.collisions.admit(8) => {
                self.collision_report(from, body)?
            }
            [0x86, 0, 71 | 72, ..] if actor.mailbox.driving.admit(64) => {
                self.car_motion(from, body)?
            }
            [0x86, 0, 198, ..]
                if protocol::vehicles::ignition::start_command(body)
                    && actor.mailbox.vehicles.admit(8) =>
            {
                self.ignition(from, None)?
            }
            [0x86, 0, 198, ..] if actor.mailbox.signals.admit(32) => {
                self.driver_signal(from, body)?
            }
            [0x86, 0, 79, ..] if actor.mailbox.driving.admit(16) => {
                self.passenger_grid(from, body)?
            }
            [0x86, 0, 78, ..] if actor.mailbox.vehicles.admit(8) => self.inside_car(from, body)?,
            [0x86, 0, 81..=83, ..] if actor.mailbox.vehicles.admit(8) => {
                self.seat_request(from, body)?
            }
            [0x86, 0, 89 | 137, ..] if actor.mailbox.windows.admit(8) => {
                self.window_report(from, body)?
            }
            [0x86, 0, 136, ..] if actor.mailbox.items.admit(16) => self.light_stats(from, body)?,
            [0x86, 0, 140 | 141, ..] if actor.mailbox.items.admit(16) => {
                self.alarm_clock(from, body)?
            }
            [0x86, 0, 142, ..] if actor.mailbox.items.admit(16) => {
                self.adjust_placement(from, body)?
            }
            [0x86, 0, 143, ..] if actor.mailbox.items.admit(16) => {
                self.activate_item(from, body)?
            }
            [0x86, 0, 146, ..] if actor.mailbox.labels.admit(2) => {
                self.rename_carton(from, body)?
            }
            [0x86, 0, 148, ..] if actor.mailbox.lists.admit(4) => {
                actor.mailbox.global_table(body)?
            }
            [0x86, 0, 149, ..] if actor.mailbox.items.admit(16) => {
                if let Some(correction) = self.sync_item_fields(from, body)? {
                    self.members
                        .get(&from)
                        .ok_or(Error::Index)?
                        .mailbox
                        .private_reply(correction)?;
                }
            }
            [0x86, 0, 175, ..] if actor.mailbox.items.admit(16) => {
                self.step_on_glass(from, body)?
            }
            [0x86, 0, 197, ..] if actor.mailbox.windows.admit(8) => {
                if body.len() == 28 {
                    self.pane_report(from, body)?;
                } else {
                    self.door_report(from, body)?;
                }
            }
            [0x86, 0, 252, ..] if actor.mailbox.founders.admit(2) => self.found(from, body)?,
            [0x86, 1, 5..=10, ..] if actor.mailbox.trades.admit(24) => self.trade(from, body)?,
            [0x86, 0, 245 | 246 | 249, ..] if actor.mailbox.founders.admit(4) => {
                self.faction_request(from, body)?
            }
            [0x86, 0, 247 | 248 | 250 | 251 | 254, ..] if actor.mailbox.founders.admit(4) => {
                self.revise_faction(from, body)?
            }
            [0x86, 0, 134, ..] if actor.mailbox.containers.admit(8) => self.disclose(from, body)?,
            [0x86, 0, 113, ..] if actor.mailbox.messages.admit(4) => self.command(from, body)?,
            [0x86, 0, 118, ..] if actor.mailbox.marker_requests.admit(4) => {
                self.marker_request(from, body)?
            }
            [0x86, 0, 187 | 208, ..] => {
                if Query::decode(body)? == Query::Players && actor.mailbox.lists.admit(1) {
                    self.list(from)?;
                }
                // No global mod data hook is installed in this world.
            }
            [0x86, 0, 216, ..] if actor.mailbox.chunks.admit(16) => {
                let request = ChunkObjectStateRequest::decode(body)?;
                self.floor_for(from, &request.chunks);
            }
            [0x86, 0, 16, ..] if actor.mailbox.appearance.admit(2) => {
                self.human_report(from, body)?
            }
            [0x86, 0, 17 | 18, ..] if actor.mailbox.layers.admit(4) => {
                self.layer_report(from, body)?
            }
            [0x86, 0, 19, ..] if actor.mailbox.hands.admit(4) => self.hand_report(from, body)?,
            [0x86, 0, 199, ..] => actor.hotbar_report(body, self.items.has_pending(from))?,
            [0x86, 0, 152 | 173, ..] if actor.mailbox.shoves.admit(8) => {
                actor.shove_report(body)?
            }
            [0x86, 0, 209, ..] if actor.mailbox.perks.admit(8) => self.perks(from, body)?,
            [0x86, 0, 23, ..] if actor.mailbox.safety.admit(4) => {
                self.toggle_safety(from, body, Instant::now())?
            }
            [0x86, 0, 24, ..] if actor.mailbox.inspections.admit(4) => self.inspect(from, body)?,
            [0x86, 0, 120, _, 0] => self.item_action(from, body)?,
            [0x86, 0, 121, ..] => self.item_action(from, body)?,
            [0x86, 0, 120 | 122, ..] if actor.mailbox.items.admit(16) => {
                self.item_action(from, body)?
            }
            [0x86, 0, 123 | 124, ..] if actor.mailbox.items.admit(16) => {
                if let Ok(request) = protocol::construction::Request::decode(body, actor.id) {
                    self.construction(from, request)?;
                } else {
                    self.decline_activity(from, body)?;
                }
            }
            [0x86, 0, 35 | 36, ..] if actor.mailbox.messages.admit(4) => {
                let (kind, target) = Medical::decode(body).map_err(|_| Error::Field)?;
                self.medical(from, kind, target)?;
            }
            [0x86, 0, 37, ..] if actor.mailbox.messages.admit(4) => {
                self.decline_medical(from, body)?;
            }
            [0x86, 0, 87, ..] if actor.mailbox.effects.admit(40) => {
                let event = Transition::decode(body)?;
                if event.player != id {
                    return Err(Error::Index);
                }
                if let Some(climb) = event.climb() {
                    return self.begin_climb(from, event.position, climb);
                }
                if !event.substate && event.stage == 0 {
                    actor.climb = None;
                }
                if matches!(event.name, "PlayerAimState" | "PlayerStrafeState") {
                    actor.mailbox.aimed = true;
                }
                if event.visual() {
                    let bytes = event.encode(id, actor.position)?;
                    self.events.run(
                        Event {
                            session: from,
                            action: Action::Animation,
                        },
                        || {
                            self.nearby(from, id, bytes, Mode::Ordered(Channel(0)));
                            Ok::<_, Error>(())
                        },
                    )?;
                }
            }
            [0x86, 0, 180, ..] if actor.mailbox.effects.admit(40) => {
                let noise = Shout::decode(body)?;
                if noise.player != id
                    || noise.position.map(f64::from) != actor.position.map(|p| f64::from(p.floor()))
                {
                    return Err(Error::Field);
                }
                actor.mailbox.pending_shout = Some((noise, Instant::now()));
            }
            [0x86, 0, 177, .., 2] if actor.mailbox.effects.admit(40) => {
                if let Ok(player) = Shout::speaker(body) {
                    if player != id || !actor.mailbox.shouts.admit(1) {
                        return Err(Error::Field);
                    }
                    let position = actor.position;
                    let noise = actor
                        .mailbox
                        .pending_shout
                        .take()
                        .filter(|(report, received)| {
                            received.elapsed() < Duration::from_secs(1)
                                && report.position.map(f64::from)
                                    == position.map(|p| f64::from(p.floor()))
                        })
                        .map(|(report, _)| report);
                    return self.shout(from, id, noise);
                }
                let (owner, cue) = protocol::services::Voice::decode(body)?;
                if owner != id {
                    return Err(Error::Index);
                }
                self.sound(from, id, cue.encode(id)?)?;
            }
            [0x86, 0, 183, ..]
                if actor.mailbox.tile_sounds.admit(2) && actor.mailbox.effects.admit(40) =>
            {
                let position = actor.position;
                self.tile_sound(from, id, position, body)?;
            }
            [0x86, 0, 177 | 184, ..] if actor.mailbox.effects.admit(40) => {
                let sound = Sound::decode(body)?;
                if sound.player != id || !allowed(sound) {
                    return Err(Error::Field);
                }
                self.sound(from, id, sound.encode(id)?)?;
            }
            [0x86, 0, 210, 0, 0, 0, 0, 0] if actor.mailbox.effects.admit(40) => {
                self.nearby(from, id, social::equipped(id)?, Mode::Reliable);
            }
            [0x86, 1, 37, ..] if actor.mailbox.effects.admit(40) => self.station.report(body)?,
            [0x86, 1, 41, ..] if actor.mailbox.effects.admit(40) => {
                if let Request::Radio(routing) = Request::decode(body, |_| None)? {
                    let verified = if let Some(route) = routing.routes().next() {
                        // Accepted coordinates are finite and bounded by 65536.
                        // ID 297 can lead the independent movement channel.
                        let [x, y, _] = actor.position.map(|value| value.floor() as i32);
                        if route.frequency != 0
                            || route.distance != 100
                            || route.position[0].abs_diff(x) > 3
                            || route.position[1].abs_diff(y) > 3
                        {
                            return Err(Error::Field);
                        }
                        social::Routing::proximity([x, y])?
                    } else {
                        routing
                    };
                    self.nearby(from, id, verified.encode(id)?, Mode::Ordered(Channel(0)));
                }
            }
            [0x86, 0, 213, ..] if actor.mailbox.messages.admit(4) => {
                self.speech_color(from, body)?
            }
            [0x86, 1, 16 | 18, ..] if actor.mailbox.messages.admit(4) => {
                match Request::decode(body, |chat| actor.mailbox.kind(chat))? {
                    Request::Chat {
                        id,
                        kind,
                        author,
                        text,
                    } if author == actor.username.as_ref() && !text.contains(['<', '>']) => {
                        let event = Event {
                            session: from,
                            action: Action::Chat(id),
                        };
                        let mut text = text.to_owned();
                        if self.events.permits(event, Edit::Text(&mut text)) {
                            let result = if text.contains(['<', '>']) {
                                Err(Error::Field)
                            } else {
                                self.chat(from, id, kind, &text)
                            };
                            self.events.emit(if result.is_ok() {
                                Outcome::Applied(event)
                            } else {
                                Outcome::Rejected(event)
                            });
                            result?;
                        }
                    }
                    Request::StartWhisper { author, recipient }
                        if author == actor.username.as_ref() =>
                    {
                        self.whisper(from, recipient)?
                    }
                    _ => return Err(Error::Field),
                }
            }
            _ => return Err(Error::Message),
        }
        Ok(())
    }

    /// Offers one vocal cue from authenticated `id` and any matching `noise`.
    ///
    /// Both envelopes belong to the same decision for generation `from`.
    /// No client-provided radius, multiplier or stress setting is forwarded.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable source identities and positions before any send.
    fn shout(&self, from: SessionId, id: OnlineId, noise: Option<Shout>) -> Result<(), Error> {
        self.events.run(
            Event {
                session: from,
                action: Action::Sound,
            },
            || {
                let cue = Shout::voice(id)?;
                if let Some(noise) = noise {
                    let [x, y, _] = noise.position.map(f64::from);
                    let packet: Body = noise.encode()?.into();
                    for session in self.index.observers(from) {
                        if let Some(peer) = self.members.get(&session)
                            && (f64::from(peer.position[0]) - x).powi(2)
                                + (f64::from(peer.position[1]) - y).powi(2)
                                <= 30.0 * 30.0
                        {
                            peer.mailbox
                                .send(packet.clone(), Mode::Reliable, Some((id, from)));
                        }
                    }
                }
                self.nearby(from, id, cue, Mode::Reliable);
                Ok(())
            },
        )
    }

    /// Offers a validated player cue `body` from `id` in session `from`.
    ///
    /// # Errors
    ///
    /// Reports an invalid delivery context. A policy veto suppresses the event.
    fn sound(&self, from: SessionId, id: OnlineId, body: Vec<u8>) -> Result<(), Error> {
        self.events.run(
            Event {
                session: from,
                action: Action::Sound,
            },
            || {
                self.nearby(from, id, body, Mode::Reliable);
                Ok(())
            },
        )
    }

    /// Offers a standalone sound from `body` to current observers of `from`.
    ///
    /// The sender's approved tile `position` bounds the cue's origin. Delivery
    /// requires the same visible generation of `id`. A veto suppresses playback.
    ///
    /// # Errors
    ///
    /// Rejects malformed or indexed cues, unapproved names and remote origins.
    fn tile_sound(
        &self,
        from: SessionId,
        id: OnlineId,
        position: [f32; 3],
        body: &[u8],
    ) -> Result<(), Error> {
        let cue = PlayWorldSound::decode(body)?;
        let [x, y, z] = cue.position.map(f64::from);
        let [px, py, pz] = position.map(|v| f64::from(v.floor()));
        if cue.name != "SmashWindow" || (px - x).abs() > 1.0 || (py - y).abs() > 1.0 || pz != z {
            return Err(Error::Field);
        }
        self.events.run(
            Event {
                session: from,
                action: Action::Sound,
            },
            || {
                // Standalone messages use identical framing in both directions.
                // Only allocate the validated body if a listener is in range.
                let mut shared = None;
                for observer in self.index.observers(from) {
                    if let Some(member) = self.members.get(&observer)
                        && (f64::from(member.position[0]) - x).abs() <= 70.0
                        && (f64::from(member.position[1]) - y).abs() <= 70.0
                    {
                        let sound = shared.get_or_insert_with(|| Body::from(body));
                        member
                            .mailbox
                            .send(sound.clone(), Mode::Reliable, Some((id, from)));
                    }
                }
                Ok(())
            },
        )
    }

    /// Returns only confirmed members to `from`, sorted by online ID.
    ///
    /// # Errors
    ///
    /// Rejects unavailable sessions and rosters exceeding the game limit.
    fn list(&self, from: SessionId) -> Result<(), Error> {
        let target = self.members.get(&from).ok_or(Error::Index)?;
        let mut visible: Vec<_> = self.members.values().collect();
        visible.sort_unstable_by_key(|member| member.id.0);
        let entries: Vec<_> = visible
            .into_iter()
            .map(|member| Player {
                account: &member.username,
                display: &member.username,
                ping: member.mailbox.ping.load(Ordering::Relaxed),
            })
            .collect();
        target
            .mailbox
            .send(roster(&entries)?.into(), Mode::Reliable, None);
        Ok(())
    }

    /// Shares a single `body` with current observers of `from` using `mode`.
    /// Delivery rechecks that `id` still belongs to this generation.
    pub(super) fn nearby(&self, from: SessionId, id: OnlineId, body: Vec<u8>, mode: Mode) {
        let body: Body = body.into();
        for observer in self.index.observers(from) {
            if let Some(member) = self.members.get(&observer) {
                member.mailbox.send(body.clone(), mode, Some((id, from)));
            }
        }
    }

    /// Routes validated `text` from `from` on its authorized channel `id`
    /// according to `kind`. The client already displayed its own line.
    ///
    /// # Errors
    ///
    /// Rejects invalid membership, unsupported kinds and unencodable strings.
    fn chat(&self, from: SessionId, id: ChatId, kind: Kind, text: &str) -> Result<(), Error> {
        let sender = self.members.get(&from).ok_or(Error::Index)?;
        let body: Body = social::message(id, kind, &sender.username, text)?.into();
        let deliver = |member: &Presence| member.mailbox.send(body.clone(), Mode::Reliable, None);
        match kind {
            Kind::General => {
                for (session, member) in &self.members {
                    if *session != from {
                        deliver(member);
                    }
                }
            }
            Kind::Say | Kind::Shout => {
                let range = if kind == Kind::Say { 30.0 } else { 60.0 };
                for peer in self.index.observers(from) {
                    if let Some(member) = self.members.get(&peer)
                        && distance(sender, member) < range * range
                    {
                        deliver(member);
                    }
                }
            }
            Kind::Faction if sender.mailbox.faction == Some(id) => {
                for (session, member) in &self.members {
                    if *session != from && member.mailbox.faction == Some(id) {
                        deliver(member);
                    }
                }
            }
            Kind::Whisper => {
                let peer = sender.mailbox.private.get(&id).ok_or(Error::Index)?;
                let recipient = self.members.get(peer).ok_or(Error::Index)?;
                if recipient.mailbox.private.get(&id) != Some(&from) {
                    return Err(Error::Index);
                }
                deliver(recipient);
            }
            _ => return Err(Error::Message),
        }
        Ok(())
    }

    /// Commits a normalized speech color in `body` for the session `from`.
    ///
    /// # Errors
    ///
    /// Rejects another local slot, invalid components or an invalid policy replacement.
    fn speech_color(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let [Value::I16(0), Value::F32(r), Value::F32(g), Value::F32(b)] = fields.as_slice() else {
            return Err(Error::Field);
        };
        let sender = self.members.get_mut(&from).ok_or(Error::Index)?;
        let mut rgb = [*r, *g, *b];
        let valid = |rgb: &[f32; 3]| rgb.iter().all(|v| (0.0..=1.0).contains(v));
        if !valid(&rgb) {
            return Err(Error::Field);
        }
        if sender.mailbox.speech == rgb {
            return Ok(());
        }
        let event = Event {
            session: from,
            action: Action::ChangeTextColor,
        };
        if !self.events.permits(event, Edit::SpeechColor(&mut rgb)) {
            return Ok(());
        }
        if !valid(&rgb) || sender.mailbox.speech == rgb {
            self.events.emit(Outcome::Rejected(event));
            return Err(Error::Field);
        }
        let id = sender.id;
        let [r, g, b] = rgb.map(Value::F32);
        let packet: Body = reference::encode(213, Direction::Server, &[Value::I16(id.0), r, g, b])
            .map_err(|_| {
                self.events.emit(Outcome::Rejected(event));
                Error::Field
            })?
            .into();
        sender.mailbox.speech = rgb;
        sender.intro = None;
        for (&session, observer) in &self.members {
            if session != from {
                observer
                    .mailbox
                    .send(packet.clone(), Mode::Reliable, Some((id, from)));
            }
        }
        self.events.emit(Outcome::Applied(event));
        Ok(())
    }

    /// Opens a two-party channel between `from` and the live `recipient`.
    ///
    /// # Errors
    ///
    /// Rejects self-targets, congested participants, more than
    /// sixteen simultaneous partners and exhausted channel IDs.
    fn whisper(&mut self, from: SessionId, recipient: &str) -> Result<(), Error> {
        let sender = self.members.get(&from).ok_or(Error::Index)?;
        let Some((&to, target)) = self
            .members
            .iter()
            .find(|(_, p)| p.username.as_ref() == recipient)
        else {
            let body = reference::encode(278, Direction::Server, &[Value::Utf(recipient)])
                .map_err(|_| Error::Field)?;
            return sender.mailbox.private_reply(body.into());
        };
        if to == from {
            return Err(Error::Index);
        }
        if sender.mailbox.private.values().any(|peer| *peer == to) {
            return Ok(());
        }
        if [sender, target]
            .iter()
            .any(|p| p.mailbox.private.len() >= 16 || p.mailbox.tx.capacity() < 2)
        {
            return Err(Error::Length);
        }
        let id = ChatId(self.next_private.max(6));
        let body: Body = social::join(
            id,
            Kind::Whisper,
            Some((&sender.username, &target.username)),
        )?
        .into();
        let next = id.0.checked_add(1).ok_or(Error::Length)?;
        let event = Event {
            session: from,
            action: Action::Whisper(to),
        };
        if !self.events.permits(event, Edit::None) {
            return Ok(());
        }
        self.next_private = next;
        for (session, peer) in [(from, to), (to, from)] {
            let member = self.members.get_mut(&session).ok_or(Error::Index)?;
            member.mailbox.private.insert(id, peer);
            member.mailbox.send(body.clone(), Mode::Reliable, None);
            member.mailbox.send(MAIN_TAB.clone(), Mode::Reliable, None);
        }
        self.events.emit(Outcome::Applied(event));
        Ok(())
    }

    /// Routes a medical `kind` between `from` and `target` at close range.
    ///
    /// The reference limits each horizontal axis to two tiles. Require consent
    /// within thirty seconds. Neither message changes health or discloses it.
    ///
    /// # Errors
    ///
    /// Rejects mismatched, stale, distant, self-targeted or unsolicited replies.
    fn medical(&mut self, from: SessionId, kind: Medical, target: OnlineId) -> Result<(), Error> {
        let sender = self.members.get(&from).ok_or(Error::Index)?;
        let id = sender.id;
        let to = self
            .index
            .observers(from)
            .find(|peer| {
                self.members.get(peer).is_some_and(|p| {
                    p.id == target
                        && (p.position[2] - sender.position[2]).abs() < 1.0
                        && (p.position[0] - sender.position[0]).abs() <= 2.0
                        && (p.position[1] - sender.position[1]).abs() <= 2.0
                })
            })
            .ok_or(Error::Index)?;
        let now = Instant::now();
        let body: Body = kind.encode(id, target).map_err(|_| Error::Index)?.into();
        let event = Event {
            session: from,
            action: Action::Medical { kind, peer: to },
        };
        match kind {
            Medical::Request => {
                let peer = self.members.get_mut(&to).ok_or(Error::Index)?;
                if peer
                    .mailbox
                    .invitation
                    .is_some_and(|(_, expiry)| expiry > now)
                {
                    return Err(Error::Field);
                }
                if !self.events.permits(event, Edit::None) {
                    return Ok(());
                }
                peer.mailbox.invitation = Some((from, now + Duration::from_secs(30)));
            }
            Medical::Accept => {
                if !sender
                    .mailbox
                    .invitation
                    .is_some_and(|(source, expiry)| source == to && expiry > now)
                {
                    return Err(Error::Field);
                }
                if !self.events.permits(event, Edit::None) {
                    return Ok(());
                }
                self.members
                    .get_mut(&from)
                    .ok_or(Error::Index)?
                    .mailbox
                    .invitation = None;
                self.members
                    .get_mut(&to)
                    .ok_or(Error::Index)?
                    .mailbox
                    .consent = Some((from, now + Duration::from_secs(30)));
            }
        }
        self.members.get(&to).ok_or(Error::Index)?.mailbox.send(
            body,
            Mode::Reliable,
            Some((id, from)),
        );
        self.events.emit(Outcome::Applied(event));
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/udp/replication/services.rs"]
mod tests;
