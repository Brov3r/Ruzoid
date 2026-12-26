//! Timed equipment changes staged by the tick and committed by SQLite.
//!
//! Every proposed change is isolated from live inventory until the worker
//! confirms the whole transaction. A disconnect cancels only unsubmitted
//! actions. A committed drop remains in the world after its owner leaves.

mod alarms;
mod bandages;
mod building;
mod cargo;
mod cartons;
mod craft;
mod fields;
mod glass;
mod held;
mod labels;
mod lights;
mod placement;
mod stationary;
/// One database worker request for a cold, validated object address.
pub(in crate::udp) use stationary::Explore;

use super::{Body, Hub, Presence, windows};
use crate::{
    events::{Action, Edit, Event, Location, Notice, StationKey},
    profiles::{self, FloorDrop, MAX_SQUARE_DROPS, MAX_WORLD_DROPS},
    udp::auth::Work,
};
use net::Mode;
use protocol::{
    character::{Clothing, Inventory},
    connected::{Appearance, OnlineId},
    equipment::{
        ActionId, Actor, Container, Equip, Group, Hand, Hands, ItemId, Packet, Phase, Source,
        StationPair, Unequip, Wear, reject_action,
    },
    login::Error,
    objects::{
        BagDeposit, BagRoute, BagTransfer, DepositSource, GroundBagTransfer, Object, Pickup,
        Response, Square, StationPeer, StationTransfer, VehicleTransfer, floor_item, reindex_floor,
        reject_transfer, transfer_rejection,
    },
    raknet::Channel,
};
use stationary::{Destination, WorldChange};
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
    /// Immutable diagnostic context identifying the originating session and item.
    event: Event,
    /// Last inventory before this action, ignoring position during comparison.
    previous: Inventory,
    /// Proposed snapshot sharing the original character and immutable garments.
    next: Inventory,
    /// Ground record entering or leaving this character in the same transaction.
    transfer: Option<Transfer>,
    /// Sends success only after SQLite commits.
    reply: oneshot::Sender<bool>,
}

/// Executes only on the dedicated database thread.
impl Job {
    /// Serializes both snapshots off the tick and commits them on `db`.
    ///
    /// # Errors
    ///
    /// Propagates invalid character state, conflicts or SQLite failures.
    fn commit(&self, db: &mut rusqlite::Connection) -> anyhow::Result<()> {
        if let Action::StepOnGlass { square, part } = self.event.action {
            let tx = db.transaction()?;
            profiles::wound::step(
                &tx,
                self.player,
                self.reset,
                &self.previous,
                &self.next,
                square,
                part,
            )?;
            return Ok(tx.commit()?);
        }
        if let Action::RemoveBandage { item, part, .. } = self.event.action {
            let tx = db.transaction()?;
            crate::udp::join::bandage::save_removal(
                &tx,
                self.player,
                self.reset,
                &self.previous,
                &self.next,
                part,
                item,
            )?;
            return Ok(tx.commit()?);
        }
        if let Action::Bandage {
            reference,
            item,
            part,
        } = self.event.action
        {
            let tx = db.transaction()?;
            crate::udp::join::bandage::save(
                &tx,
                self.player,
                self.reset,
                &self.previous,
                &self.next,
                protocol::equipment::ApplyBandage {
                    action: reference,
                    item,
                    part,
                },
            )?;
            return Ok(tx.commit()?);
        }
        if let Action::Craft { recipe, item, .. } = self.event.action {
            return profiles::replace_craft(
                db,
                self.player,
                self.reset,
                &self.previous,
                &self.next,
                recipe,
                item,
            );
        }
        if let Some(Transfer::Stationary(edit)) = &self.transfer
            && let Some(second) = &edit.second
        {
            return edit.source.replace_pair(
                db,
                self.player,
                self.reset,
                &self.previous,
                &self.next,
                [&edit.moved, &second.moved],
            );
        }
        if let Some(Transfer::Stationary(edit)) = &self.transfer
            && let Some(peer) = &edit.peer
        {
            return match peer {
                WorldChange::Lift(lift) => {
                    edit.source
                        .accept_floor(db, self.reset, &lift.source, &edit.moved)
                }
                WorldChange::Slot(dest) => {
                    edit.source
                        .send_to(db, self.reset, &edit.moved, &dest.source)
                }
                WorldChange::Drop(row) => {
                    edit.source.send_to_floor(db, self.reset, &edit.moved, row)
                }
            };
        }
        let previous = self.previous.to_character()?;
        let next = self.next.to_character()?;
        let player = self.player;
        let reset = self.reset;
        match &self.transfer {
            Some(Transfer::Construction(change)) => {
                change
                    .edit
                    .commit(db, player, reset, &self.previous, &self.next)
            }
            Some(Transfer::Alarm(change)) => change.before.save_alarm(db, reset, &change.clock),
            Some(Transfer::Placement(change)) => {
                change
                    .before
                    .save_placement(db, reset, &change.item, change.offsets)
            }
            Some(Transfer::Carton(edit)) => profiles::replace_carton(
                db,
                player,
                reset,
                &previous,
                &next,
                (edit.before, edit.after),
                &edit.definitions,
            ),
            Some(Transfer::Cargo(edit)) => profiles::replace_cargo(
                db,
                player,
                reset,
                &previous,
                &next,
                profiles::Cargo {
                    vehicle: edit.request.vehicle,
                    part: edit.request.part,
                    deposit: edit.request.deposit,
                    definitions: &edit.definitions,
                },
                &edit.moved,
            ),
            Some(Transfer::Stationary(edit)) => profiles::replace_stationary(
                db,
                player,
                reset,
                &previous,
                &next,
                &edit.source,
                &edit.moved,
            ),
            Some(Transfer::GroundBag {
                source,
                replacement,
                moved,
                ..
            }) => profiles::replace_floor_bag(
                db,
                player,
                reset,
                &previous,
                &next,
                (source, replacement),
                moved,
            ),
            Some(Transfer::Pickup(lift)) => {
                profiles::pickup_inventory(db, player, reset, &previous, &next, &lift.source)
            }
            Some(Transfer::Drop(drop)) => {
                profiles::save_inventory(db, player, reset, &previous, &next, Some(drop))
            }
            None => profiles::save_inventory(db, player, reset, &previous, &next, None),
        }
    }

    /// Compares the stored character on `db` and reports the atomic result.
    pub(in crate::udp) fn run(self, db: &mut rusqlite::Connection) {
        let result = self.commit(db);
        if let Err(error) = &result {
            tracing::error!(
                client_id = self.event.session.0,
                player_id = self.player.0,
                reset_id = self.reset,
                action = ?self.event.action,
                error = %error,
                "inventory transaction failed"
            );
        } else {
            tracing::debug!(
                client_id = self.event.session.0,
                player_id = self.player.0,
                reset_id = self.reset,
                action = ?self.event.action,
                "inventory transaction committed"
            );
        }
        if self.reply.send(result.is_ok()).is_err() {
            tracing::debug!("inventory result arrived during shutdown");
        }
    }
}

/// The precise record reserved on one square until the worker replies.
#[derive(Clone)]
enum Transfer {
    /// One physical construction slot and the matching inventory exchange.
    Construction(
        /// Shared by the simulation and the dedicated SQLite owner.
        Arc<building::Change>,
    ),
    /// One vehicle compartment and its immutable post-commit contents.
    Cargo(
        /// Shared by the tick and the single storage worker.
        Arc<cargo::Change>,
    ),
    /// In-place adjustment of a loose supply.
    Placement(
        /// Both validated placements, including the saved rotation.
        Arc<placement::Change>,
    ),
    /// Change one schedule without removing the floor object.
    Alarm(
        /// Both validated placements and the updated clock record.
        Arc<alarms::Change>,
    ),
    /// Furniture moving between one tile and the player's root.
    Carton(
        /// Candidate states and pre-encoded observer notification.
        Arc<cartons::Change>,
    ),
    /// One direct transfer involving at least one authorized stationary slot.
    Stationary(
        /// Shared plans remain immutable across the worker boundary.
        Arc<stationary::Change>,
    ),
    /// Change one child without removing or reinserting its parent.
    GroundBag {
        /// Exact placement observed at reservation time.
        source: Arc<FloorDrop>,
        /// New placement with identical location and creation time.
        replacement: Arc<FloorDrop>,
        /// Complete validated bag after the move.
        contents: Clothing,
        /// Immutable transferred instance checked by the worker.
        moved: Clothing,
        /// Public child change for existing viewers.
        change: BagChange,
    },
    /// Insert the instance removed from the actor.
    Drop(
        /// New canonical placement.
        Arc<FloorDrop>,
    ),
    /// Remove exactly the instance added to the actor.
    Pickup(
        /// Durable claim and its encoded world notification.
        Lift,
    ),
}

/// One loose item reserved for removal from a known tile.
#[derive(Clone)]
struct Lift {
    /// Unchanged original placement compared inside the transaction.
    source: Arc<FloorDrop>,
    /// Validated square removal shared by the owner and existing observers.
    removal: Body,
}

/// Resolves the immutable identity shared by both owners.
impl Transfer {
    /// Checks both endpoints for conflicts with the proposed `square`.
    fn reserves(&self, square: Square) -> bool {
        self.reservation().0 == square
            || matches!(self,Self::Construction(c) if c.host==square || c.opposite==square)
            || matches!(self,Self::Stationary(edit) if edit.other_square()==Some(square))
    }

    /// Checks both instance claims of a paired move and the primary claim otherwise.
    fn claims(&self, item: ItemId) -> bool {
        self.reservation().1 == item
            || matches!(self, Self::Construction(c) if c.edit.consumed.contains(&item) || c.edit.returned==Some(item))
            || matches!(self, Self::Stationary(edit) if edit.second.as_ref().is_some_and(|v| v.moved.id() == item))
    }

    /// Reports whether this reservation consumes another world placement.
    fn creates_drop(&self) -> bool {
        matches!(self, Self::Drop(_))
            || matches!(self,Self::Stationary(edit) if matches!(edit.peer,Some(WorldChange::Drop(_))))
    }

    /// Returns the reserved square and instance that cannot change until settlement.
    fn reservation(&self) -> (Square, ItemId) {
        match self {
            Self::Construction(change) => (change.square, change.tool),
            Self::Alarm(change) => (change.before.square, change.before.item),
            Self::Placement(change) => (change.before.square, change.before.item),
            Self::Carton(edit) => (edit.square, edit.item),
            Self::Stationary(edit) => (edit.key.square, edit.moved.id()),
            Self::Cargo(edit) => (edit.request.square, edit.request.item),
            Self::Drop(row)
            | Self::Pickup(Lift { source: row, .. })
            | Self::GroundBag { source: row, .. } => (row.square, row.item),
        }
    }
}

/// Private messages to release once the transaction outcome is known.
enum Replies {
    /// A placement is already predicted on the sender.
    Placement(
        /// Previous setting for a known failure, absent without explicit angles.
        Option<Body>,
    ),
    /// Held power update delivered on reliable ordered channel one.
    Light {
        /// Previous activation and charge on a known failure.
        correction: Body,
        /// Committed power state and exact integer uses.
        report: Body,
        /// Updated public hand cache for future introductions.
        hands: Body,
    },
    /// Reliable schedule sent to the actor, with a fallback on known failure.
    Alarm {
        /// Authoritative full setting before the attempted update.
        correction: Body,
        /// Committed full schedule or short stop report.
        report: Body,
    },
    /// Inventory changes and completion on the shared action channel.
    Items(
        /// Already encoded bodies in delivery order.
        Vec<Body>,
    ),
    /// A single treatment with private snapshots on separate channels.
    Treatment(
        /// Each pair identifies the ordered channel and the encoded body.
        Vec<(u8, Body)>,
    ),
    /// One reliable owner update accompanying the ordered action result.
    Supplement {
        /// Owner-only reliable unordered packet.
        delta: Body,
        /// Ordered actions and channel numbers including completion.
        ordered: Vec<(u8, Body)>,
    },
}

/// Simulation-side change, waiting for its deadline or commit.
struct Pending {
    /// Original action whose final outcome must be published once.
    event: Event,
    /// Session-local cancellation reference, absent for direct untimed actions.
    reference: Option<ActionId>,
    /// Earliest permitted execution.
    deadline: Instant,
    /// Candidate inventory with the original immutable records shared.
    next: Inventory,
    /// Prevalidated public appearance for future introductions.
    appearance: Option<Appearance>,
    /// Optional clothing update for the owner and observers.
    clothing: Option<Body>,
    /// Layer details accompanying an updated clothing list.
    visuals: Option<Body>,
    /// Private hand notification followed by its public projection.
    hands: Option<(Body, Body)>,
    /// True for ID 120, including transfers entirely inside the character.
    transaction: bool,
    /// Notifications selected after the worker finishes.
    replies: Replies,
    /// Optional ground change reserved until completion.
    transfer: Option<Transfer>,
    /// Replacement entries prepared for a drop or a shifted square suffix.
    placements: Vec<Placed>,
    /// Present after the commit is no longer cancellable.
    result: Option<oneshot::Receiver<bool>>,
}

/// One committed ground item shared by every loading observer.
struct Placed {
    /// Complete original row needed for an exact conditional claim.
    row: Arc<FloorDrop>,
    /// Dictionary-validated instance shared with a pickup proposal.
    garment: Clothing,
    /// Already encoded ground insertion, shared by every queued delivery.
    body: Body,
}

/// Publishes only validated records from admission or a committed operation.
impl Placed {
    /// Shares the encoded `row` across observers while retaining `garment` for pickup.
    fn new(row: Arc<FloorDrop>, garment: Clothing) -> Self {
        Self {
            body: Body::from(row.body.as_slice()),
            row,
            garment,
        }
    }

    /// Prepares a later replay at the new square `index`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent stored framing or an unrepresentable index.
    fn shifted(&self, index: usize) -> Result<Self, Error> {
        let mut body = self.row.body.clone();
        reindex_floor(&mut body, i32::try_from(index).map_err(|_| Error::Index)?)?;
        Ok(Self::new(
            Arc::new(FloorDrop {
                item: self.row.item,
                square: self.row.square,
                record: self.row.record.clone(),
                body,
            }),
            self.garment.clone(),
        ))
    }
}

/// A committed change to the direct contents of one world container.
#[derive(Clone)]
struct BagChange {
    /// Stable child identity, independent of bag and placement index.
    item: ItemId,
    /// True for an insertion, false for a removal.
    deposit: bool,
    /// Shared ID 125 or 126 with no player inventory endpoint.
    body: Body,
}

/// Coalesces unsent updates for one observer and one container.
impl BagChange {
    /// Adds this update to `changes`, cancelling a previously unseen deposit.
    ///
    /// A removal followed by an addition must survive because a returning
    /// subtree can have changed. The initial and final child counts bound storage.
    fn defer(&self, changes: &mut Vec<Self>) {
        if !self.deposit
            && let Some(index) = changes
                .iter()
                .position(|old| old.deposit && old.item == self.item)
        {
            changes.remove(index);
        } else {
            changes.push(self.clone());
        }
    }
}

/// One active proposal per player and a chunk index for persisted floor items.
#[derive(Default)]
pub(super) struct Store {
    /// Single CarNormal's committed containers, indexed by part ordinal minus one.
    pub(super) cargo: [Vec<Clothing>; 6],
    /// Inventory owners reserved until the dual write completes.
    pub(super) settlements: HashSet<SessionId>,
    /// Validated item dictionary shared with admission and the SQLite worker.
    definitions: Option<Arc<protocol::character::Definitions>>,
    /// Object origins and revisions, independent of client-visible indices.
    furniture: world::furniture::Layout,
    /// Runtime-only labels bounded by the finite set of original cardboard boxes.
    carton_labels: HashMap<world::furniture::Address, Box<str>>,
    /// Snapshot deltas against the base map.
    cartons: cartons::Changes,
    /// Declared object slots, current snapshots and authorized spectators.
    stations: HashMap<StationKey, stationary::Station>,
    /// In-flight first disclosures, coalesced by exact object and slot.
    opening: HashMap<StationKey, stationary::Opening>,
    /// Nearby queries awaiting a matching authoritative position, never a permission.
    approaching: HashMap<SessionId, Vec<stationary::Interest>>,
    /// Bounded subscriptions for unloading cold map slots per generation.
    visits: HashMap<SessionId, VecDeque<StationKey>>,
    /// Squares where the base object list prevents assuming a floor index of zero.
    occupied: HashSet<Square>,
    /// Missed stationary updates for known slots, scoped to a generation.
    missed: HashMap<SessionId, HashMap<StationKey, Vec<BagChange>>>,
    /// Hours since the simulation calendar origin.
    hours: f64,
    /// Last ten-minute interval sampled for active lights.
    light_interval: u128,
    /// At most one entry per distinct held light awaiting a free owner.
    due_lights: VecDeque<(SessionId, ItemId)>,
    /// One cancellable or submitted proposal per authenticated generation.
    pending: HashMap<SessionId, Pending>,
    /// Earliest next report of sustained SQLite queue pressure across all sessions.
    next_pressure_report: Option<Instant>,
    /// Committed instances, grouped by eight-tile chunk.
    chunks: HashMap<[i32; 2], Vec<Placed>>,
    /// Current recipients per ground instance, including queued introductions.
    viewers: HashMap<ItemId, HashSet<SessionId>>,
    /// Per-observer paced delivery scoped to the current session.
    loading: HashMap<SessionId, VecDeque<Body>>,
    /// Changes missed outside the window, keyed by container and generation.
    deferred: HashMap<(ItemId, SessionId), Vec<BagChange>>,
}

/// Checks `reference` against the half-ring for `actor` in the selected `transaction` namespace.
pub(super) fn fresh(actor: &Presence, reference: ActionId, transaction: bool) -> bool {
    reference.0 != 0
        && actor.completed[usize::from(transaction)].is_none_or(|last| {
            let delta = (255 + u16::from(reference.0) - u16::from(last.0)) % 255;
            (1..=127).contains(&delta)
        })
}

/// Creates a positive candidate identity for a server-issued item.
///
/// The worker reserves it in the same transaction as the character. A collision
/// fails the operation before the new item can be announced.
///
/// # Errors
///
/// Rejects a candidate outside the positive signed integer range.
fn instance() -> Result<ItemId, Error> {
    use std::hash::{BuildHasher, RandomState};
    let number = RandomState::new().hash_one(()) % 2_147_483_647 + 1;
    Ok(ItemId(i32::try_from(number).map_err(|_| Error::Field)?))
}

/// Returns the chunk key for `square` in the current Build 42 grid.
pub(super) fn chunk(square: Square) -> [i32; 2] {
    [square.x / 8, square.y / 8]
}

/// Returns the center of the automatic floor window for an approved `position`.
pub(super) fn floor_center([x, y, _]: [f32; 3]) -> [i32; 2] {
    // Approved tile coordinates are finite and in 0..65536.
    [x, y].map(|tile| (tile / 8.0).floor() as i32)
}

/// Tests whether `square` belongs to the chunks loaded automatically by `member`.
pub(super) fn in_floor_window(member: &Presence, square: Square) -> bool {
    let [x, y] = chunk(square);
    let [cx, cy] = floor_center(member.position);
    let radius = i32::from((member.width / 2).min(6));
    (x - cx).abs() <= radius && (y - cy).abs() <= radius
}

/// Checks distance, floor and committed `map` boundaries between `position` and `square`.
fn reachable(map: &windows::Changes, position: [f32; 3], square: Square) -> bool {
    let (Ok(x), Ok(y)) = (u16::try_from(square.x), u16::try_from(square.y)) else {
        return false;
    };
    let target = [square.x, square.y, i32::from(square.z)];
    (world::geometry::reachable(position, target)
        || (map.mapped && building::changed_reach(map, position, target)))
        && map.clear_reach(
            position,
            [f32::from(x) + 0.5, f32::from(y) + 0.5, f32::from(square.z)],
        )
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
    /// A direct inventory transfer to or from the installed vehicle.
    Cargo(
        /// Parsed endpoints checked against the current car before staging.
        VehicleTransfer,
    ),
    /// Move directly from one object into another object or onto a floor.
    Relocate {
        /// Disclosed source slot.
        source: StationKey,
        /// Separate world endpoint.
        destination: Destination,
    },
    /// Direct move between an admitted actor and a fixed object slot.
    Stationary(
        /// Both endpoints, including the authenticated player's optional carried bag.
        stationary::Route,
    ),
    /// Remove a layer or clear hands before an optional transfer.
    Unequip {
        /// Whether the instance is currently held.
        held: bool,
        /// Short form used before dropping or placing a held item.
        quick: bool,
    },
    /// Move an existing root item to one or both hands.
    Equip(
        /// Requested occupancy.
        Hand,
    ),
    /// Move a direct child across a placed container boundary.
    GroundBag(
        /// Authenticated actor's proposed endpoints and instance.
        GroundBagTransfer,
    ),
    /// Move between the root and a bag, or directly between two bags.
    Bag {
        /// The endpoint used for the private content update.
        request: BagTransfer,
        /// Present only on a direct transfer between carried bags.
        deposit: Option<BagDeposit>,
    },
    /// Wear one owned garment, replacing the occupant of its canonical location.
    Wear,
    /// Transfer one loose instance from the floor.
    Pickup {
        /// Verified claim containing the actual instance ID.
        request: Pickup,
        /// Destination when the actor bypasses the root.
        deposit: Option<BagDeposit>,
    },
    /// Place one unworn garment on the specified nearby tile.
    Drop {
        /// Validated destination requested by the actor.
        square: Square,
        /// Source if the actor bypasses the root.
        bag: Option<BagTransfer>,
    },
}

/// Locates the transfer namespace for a given action.
impl Operation {
    /// Returns the affected square for a transfer, otherwise no ground mutation.
    fn square(self) -> Option<Square> {
        match self {
            Self::Stationary(route) => Some(route.key.square),
            // Cargo reserves the car instead of a stationary floor tile.
            Self::Cargo(_) => None,
            Self::Relocate { source, .. } => Some(source.square),
            Self::GroundBag(request) => Some(request.square),
            Self::Drop { square, .. }
            | Self::Pickup {
                request: Pickup { square, .. },
                ..
            } => Some(square),
            Self::Unequip { .. } | Self::Wear | Self::Equip(_) | Self::Bag { .. } => None,
        }
    }

    /// Selects the reference namespace and cancellation packet.
    fn transaction(self) -> bool {
        matches!(
            self,
            Self::Bag { .. }
                | Self::GroundBag(_)
                | Self::Stationary(_)
                | Self::Cargo(_)
                | Self::Relocate { .. }
                | Self::Pickup { .. }
                | Self::Drop { .. }
        )
    }

    /// Returns the single-item processing time before policy adjustment.
    fn duration(self) -> Duration {
        Duration::from_millis(match self {
            Self::Equip(_) | Self::Unequip { quick: true, .. } => 20,
            Self::Drop { bag: None, .. } => 10,
            Self::Drop { bag: Some(_), .. } => 1200,
            Self::Bag {
                request:
                    BagTransfer {
                        route: BagRoute::Store,
                        ..
                    },
                deposit: None,
            } => 288,
            Self::Bag { .. } => 720,
            _ => 1000,
        })
    }
}

/// One request after structural and inventory checks.
struct Proposal {
    /// Owner's current online identity.
    id: OnlineId,
    /// Character whose inventory is checked.
    event: Event,
    /// Validated operation.
    kind: Operation,
    /// Primary inventory or floor instance affected by the action.
    item: ItemId,
    /// Identifier echoed to the requesting client.
    reference: ActionId,
}

/// Stages a complete proposal before sending an acceptance.
impl Proposal {
    /// Checks `body` against the live `actor` and `map` in session `from`.
    ///
    /// # Errors
    ///
    /// Rejects a forged actor, unknown instance, wrong equipment state or distant drop.
    fn read(
        from: SessionId,
        actor: &Presence,
        map: &windows::Changes,
        body: &[u8],
    ) -> Result<Self, Error> {
        let id = actor.id;
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Field)?;
        let (kind, reference, item, action) = if let Ok(request) = Wear::decode(body, id) {
            if inventory.held(request.item) || inventory.worn(request.item) {
                return Err(Error::Field);
            }
            (
                Operation::Wear,
                request.action,
                request.item,
                Action::Wear {
                    item: request.item,
                    reference: request.action,
                },
            )
        } else if let Ok(Equip {
            action: reference,
            item,
            hand,
        }) = inventory.equip_request(body, id)
        {
            (
                Operation::Equip(hand),
                reference,
                item,
                Action::Equip {
                    reference,
                    item,
                    hand,
                },
            )
        } else if body.starts_with(&[0x86, 0, 122]) {
            let (request, quick) = Unequip::decode(body, id)
                .map(|r| (r, false))
                .or_else(|_| Unequip::decode_transfer(body, id).map(|r| (r, true)))
                .map_err(|_| Error::Field)?;
            let Unequip {
                action: reference,
                item,
            } = request;
            let held = inventory.held(item);
            let action = if held {
                Action::Release { item, reference }
            } else if inventory.worn(item) && !quick {
                Action::Unequip { item, reference }
            } else {
                return Err(Error::Field);
            };
            (Operation::Unequip { held, quick }, reference, item, action)
        } else if let Ok(request) = BagTransfer::decode(body) {
            let BagTransfer {
                action: reference,
                item,
                bag,
                route,
            } = request;
            let carried = Location::Bag(bag);
            let movement = Operation::Bag {
                request,
                deposit: None,
            };
            let (kind, from, to) = match route {
                BagRoute::Store => (movement, Location::Inventory, carried),
                BagRoute::Retrieve => (movement, carried, Location::Inventory),
                BagRoute::Drop(square) => (
                    Operation::Drop {
                        square,
                        bag: Some(request),
                    },
                    carried,
                    Location::Floor(square),
                ),
            };
            (
                kind,
                reference,
                item,
                Action::Move {
                    item,
                    reference,
                    unequip: from == Location::Inventory
                        && (inventory.worn(item) || inventory.held(item)),
                    from,
                    to,
                },
            )
        } else if let Ok(deposit) = BagDeposit::decode(body) {
            let request = deposit.destination();
            let BagTransfer {
                action: reference,
                item,
                bag,
                ..
            } = request;
            let (kind, from) = match deposit.source() {
                DepositSource::Bag(source) => (
                    Operation::Bag {
                        request,
                        deposit: Some(deposit),
                    },
                    Location::Bag(source),
                ),
                DepositSource::Floor(square) => (
                    Operation::Pickup {
                        request: Pickup {
                            action: reference,
                            item,
                            square,
                        },
                        deposit: Some(deposit),
                    },
                    Location::Floor(square),
                ),
            };
            (
                kind,
                reference,
                item,
                Action::Move {
                    item,
                    reference,
                    unequip: false,
                    from,
                    to: Location::Bag(bag),
                },
            )
        } else if let Ok(request) = VehicleTransfer::decode(body) {
            let cargo = Location::Vehicle {
                vehicle: request.vehicle,
                part: request.part,
            };
            let (source, target) = if request.deposit {
                (Location::Inventory, cargo)
            } else {
                (cargo, Location::Inventory)
            };
            (
                Operation::Cargo(request),
                request.action,
                request.item,
                Action::Move {
                    reference: request.action,
                    item: request.item,
                    from: source,
                    to: target,
                    unequip: request.deposit
                        && (inventory.worn(request.item) || inventory.held(request.item)),
                },
            )
        } else if let Ok(direct) = StationTransfer::decode(body) {
            let key = stationary::key(direct.slot())?;
            let (reference, item, peer, deposit) = match direct.peer() {
                StationPeer::Bag(request) => (
                    request.action,
                    request.item,
                    Location::Bag(request.bag),
                    request.route == BagRoute::Retrieve,
                ),
                StationPeer::Floor(request) => {
                    if !actor.known_items.contains(&request.item)
                        || !reachable(map, actor.position, request.square)
                    {
                        return Err(Error::Index);
                    }
                    (
                        request.action,
                        request.item,
                        Location::Floor(request.square),
                        true,
                    )
                }
            };
            let slot = Location::Stationary(key);
            let (from, to) = if deposit { (peer, slot) } else { (slot, peer) };
            (
                Operation::Stationary(stationary::Route {
                    key,
                    deposit,
                    direct: Some(direct),
                    second: None,
                }),
                reference,
                item,
                Action::Move {
                    item,
                    reference,
                    from,
                    to,
                    unequip: false,
                },
            )
        } else if let Ok(pair) = StationPair::decode(body, Source::Client) {
            let key = stationary::key(pair.target)?;
            let [first, second] = pair.items;
            (
                Operation::Stationary(stationary::Route {
                    key,
                    deposit: pair.deposit,
                    direct: None,
                    second: Some(second),
                }),
                pair.action,
                first,
                Action::MovePair {
                    items: pair.items,
                    reference: pair.action,
                    key,
                    deposit: pair.deposit,
                },
            )
        } else if let Ok(request) = GroundBagTransfer::decode(body) {
            if !actor.known_items.contains(&request.bag) {
                return Err(Error::Index);
            }
            let ground = Location::GroundBag {
                bag: request.bag,
                square: request.square,
            };
            let (from, to) = if request.deposit {
                (Location::Inventory, ground)
            } else {
                (ground, Location::Inventory)
            };
            (
                Operation::GroundBag(request),
                request.action,
                request.item,
                Action::Move {
                    item: request.item,
                    reference: request.action,
                    unequip: request.deposit
                        && (inventory.worn(request.item) || inventory.held(request.item)),
                    from,
                    to,
                },
            )
        } else if let Ok(request) = Pickup::decode(body) {
            (
                Operation::Pickup {
                    request,
                    deposit: None,
                },
                request.action,
                request.item,
                Action::Pickup {
                    item: request.item,
                    reference: request.action,
                    square: request.square,
                },
            )
        } else {
            let Packet::Transfer {
                action,
                phase: Phase::Request,
                actor: Actor::Primary,
                item,
                from: source,
                to: destination,
            } = Packet::decode(body, Source::Client).map_err(|_| Error::Field)?
            else {
                return Err(Error::Message);
            };
            if let (Container::Inventory(Actor::Primary), Container::Floor([x, y, z])) =
                (source, destination)
            {
                let square = Square {
                    x,
                    y,
                    z: i8::try_from(z).map_err(|_| Error::Field)?,
                };
                if inventory.held(item) || inventory.worn(item) || inventory.get(item).is_none() {
                    return Err(Error::Field);
                }
                (
                    Operation::Drop { square, bag: None },
                    action,
                    item,
                    Action::Drop {
                        item,
                        reference: action,
                        square,
                    },
                )
            } else if matches!(source, Container::Object { .. })
                && !matches!(destination, Container::Inventory(_))
            {
                let source = stationary::key(source)?;
                let destination = match destination {
                    Container::Floor([x, y, z]) => Destination::Floor(Square {
                        x,
                        y,
                        z: i8::try_from(z).map_err(|_| Error::Field)?,
                    }),
                    _ => Destination::Slot(stationary::key(destination)?),
                };
                if !reachable(map, actor.position, destination.square()) {
                    return Err(Error::Index);
                }
                (
                    Operation::Relocate {
                        source,
                        destination,
                    },
                    action,
                    item,
                    Action::Move {
                        item,
                        reference: action,
                        unequip: false,
                        from: Location::Stationary(source),
                        to: destination.location(),
                    },
                )
            } else {
                let (target, deposit) = match (source, destination) {
                    (Container::Inventory(Actor::Primary), target) => (target, true),
                    (target, Container::Inventory(Actor::Primary)) => (target, false),
                    _ => return Err(Error::Field),
                };
                let key = stationary::key(target)?;
                let slot = Location::Stationary(key);
                let (from, to) = if deposit {
                    (Location::Inventory, slot)
                } else {
                    (slot, Location::Inventory)
                };
                (
                    Operation::Stationary(stationary::Route {
                        key,
                        deposit,
                        direct: None,
                        second: None,
                    }),
                    action,
                    item,
                    Action::Move {
                        reference: action,
                        item,
                        from,
                        to,
                        unequip: deposit && (inventory.worn(item) || inventory.held(item)),
                    },
                )
            }
        };
        if matches!(kind,Operation::Drop{square,..} | Operation::Relocate{destination:Destination::Floor(square),..} if map.edits.occupied(square))
        {
            return Err(Error::Index);
        }
        // Wrapped furniture is consumed exclusively by the placement action.
        if inventory
            .get(item)
            .is_some_and(|v| v.carton_sprite().is_some())
        {
            return Err(Error::Field);
        }
        if kind
            .square()
            .is_some_and(|square| !reachable(map, actor.position, square))
            || (matches!(kind, Operation::Pickup { .. }) && !actor.known_items.contains(&item))
        {
            return Err(Error::Field);
        }
        // Each counter cycles independently through 1..=255. Treat only
        // the next half of the ring as forward progress on ordered channel 1.
        if !fresh(actor, reference, kind.transaction()) {
            return Err(Error::Field);
        }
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

    /// Checks `square` against `store` for `session` and stages the owned `garment`.
    ///
    /// Accounts for `reserved` in-flight insertions and timestamps the
    /// authoritative item using the server clock in `hours`.
    ///
    /// # Errors
    ///
    /// Rejects occupied or full tiles, unseen earlier slots, duplicate
    /// instances, exhausted global capacity and encoding failures.
    fn stage_drop(
        session: SessionId,
        store: &Store,
        square: Square,
        garment: Clothing,
        reserved: usize,
        hours: f64,
    ) -> Result<Placed, Error> {
        let item = garment.id();
        if store.occupied.contains(&square)
            || store
                .furniture
                .reserved([square.x, square.y, i32::from(square.z)])
        {
            return Err(Error::Index);
        }
        if store.viewers.contains_key(&item) || store.viewers.len() + reserved >= MAX_WORLD_DROPS {
            return Err(Error::Field);
        }
        let mut index = 0;
        for entry in store.square(square) {
            if !store
                .viewers
                .get(&entry.row.item)
                .is_some_and(|set| set.contains(&session))
            {
                return Err(Error::Field);
            }
            index += 1;
        }
        if index >= MAX_SQUARE_DROPS {
            return Err(Error::Length);
        }
        let body = floor_item(
            garment.item(),
            square,
            i32::try_from(index).map_err(|_| Error::Length)?,
            [0.5, 0.5, 0.0],
            hours,
        )?;
        let row = Arc::new(FloorDrop {
            item,
            square,
            record: garment.record().to_vec(),
            body,
        });
        Ok(Placed::new(row, garment))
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
        let mut placements = Vec::new();
        let mut reserved = 0;
        if let Some(square) = self.kind.square() {
            let other_square = match self.kind {
                Operation::Relocate { destination, .. } => Some(destination.square()),
                Operation::Stationary(route) => {
                    route.direct.and_then(|request| match request.peer() {
                        StationPeer::Floor(ground) => Some(ground.square),
                        StationPeer::Bag(_) => None,
                    })
                }
                _ => None,
            };
            let second = match self.kind {
                Operation::Stationary(route) => route.second,
                _ => None,
            };
            reserved =
                store.check_reservations(self.event.session, item, square, second, other_square)?;
        }
        let root = Container::Inventory(Actor::Online(id));
        let root_addition = |garment: &Clothing| {
            encode(Packet::Add {
                target: root,
                groups: vec![Group {
                    item: garment.item(),
                    second: None,
                }],
            })
        };
        let (accept, transfer) = match self.kind {
            Operation::Cargo(request) => {
                let (accepted, edit) = store.stage_cargo(
                    self.event.session,
                    self.id,
                    request,
                    &mut next,
                    millis,
                    &mut replies,
                )?;
                (accepted, Some(Transfer::Cargo(Arc::new(edit))))
            }
            Operation::Stationary(route) => {
                let (accepted, edit) = self.stationary(
                    store,
                    route,
                    &mut next,
                    millis,
                    &mut replies,
                    &mut placements,
                )?;
                (accepted, Some(Transfer::Stationary(Arc::new(edit))))
            }
            Operation::GroundBag(request) => {
                let session = self.event.session;
                if !store
                    .viewers
                    .get(&request.bag)
                    .is_some_and(|ids| ids.contains(&session))
                    || store.deferred.contains_key(&(request.bag, session))
                {
                    return Err(Error::Index);
                }
                let placed = store
                    .square(request.square)
                    .find(|entry| entry.row.item == request.bag && entry.garment.is_bag())
                    .ok_or(Error::Index)?;
                let mut contents = placed.garment.clone();
                let moved = if request.deposit {
                    next.set_worn(item, false)?;
                    next.clear_hands(item)?;
                    next.deposit_on_ground(&mut contents, item)?;
                    inventory.get(item)
                } else {
                    next.withdraw_from_ground(&mut contents, item)?;
                    next.get(item)
                }
                .ok_or(Error::Index)?
                .clone();
                let change = BagChange {
                    item,
                    deposit: request.deposit,
                    body: request.update(moved.item())?.into(),
                };
                if request.deposit {
                    replies.push(encode(Packet::Remove { target: root, item })?);
                    replies.push(change.body.clone());
                } else {
                    replies.push(change.body.clone());
                    replies.push(root_addition(&moved)?);
                }
                let replacement = Arc::new(placed.row.with_contents(&contents)?);
                replies.push(request.reply(id, Phase::Done(millis))?.into());
                (
                    request.reply(id, Phase::Accepted(millis))?.into(),
                    Some(Transfer::GroundBag {
                        source: placed.row.clone(),
                        replacement,
                        contents,
                        moved,
                        change,
                    }),
                )
            }
            Operation::Bag { request, deposit } => {
                let phases = |phase| match deposit {
                    Some(direct) => direct.reply(id, phase),
                    None => request.reply(id, phase),
                };
                if request.route == BagRoute::Store {
                    let moving = if let Some(source) = deposit.and_then(BagDeposit::origin) {
                        next.move_between_bags(source.bag, request.bag, item)?;
                        replies.push(source.removal(id)?.into());
                        inventory.in_bag(source.bag, item)
                    } else {
                        // Direct drags do not necessarily start an ID 122 first.
                        // Release only in the candidate tree, before changing parent.
                        next.set_worn(item, false)?;
                        next.clear_hands(item)?;
                        next.move_to_bag(request.bag, item)?;
                        replies.push(encode(Packet::Remove { target: root, item })?);
                        inventory.get(item)
                    }
                    .ok_or(Error::Index)?;
                    replies.push(
                        request
                            .addition(id, moving.item())
                            .map_err(|_| Error::Field)?
                            .into(),
                    );
                } else {
                    next.move_from_bag(request.bag, item)?;
                    replies.push(request.removal(id)?.into());
                    replies.push(root_addition(next.get(item).ok_or(Error::Index)?)?);
                }
                replies.push(phases(Phase::Done(millis))?.into());
                (phases(Phase::Accepted(millis))?.into(), None)
            }
            Operation::Unequip { .. } | Operation::Wear | Operation::Equip(_) => {
                let changed = match self.kind {
                    Operation::Equip(hand) => next.equip(item, hand)?,
                    Operation::Unequip { held: true, .. } => next.clear_hands(item)?,
                    Operation::Wear => {
                        // Only the timed action owns the displacement. The base inventory
                        // setter still rejects accidental double occupation during loading.
                        let slot = inventory.get(item).ok_or(Error::Index)?.garment().location;
                        if let Some(previous) = inventory
                            .worn_items()
                            .find(|other| other.garment().location == slot)
                        {
                            next.set_worn(previous.id(), false)?;
                        }
                        next.set_worn(item, true)?
                    }
                    _ => next.set_worn(item, false)?,
                };
                if !changed {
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
                (accept, None)
            }
            Operation::Pickup { request, deposit } => {
                let phases = |phase| match deposit {
                    Some(direct) => direct.reply(id, phase),
                    None => request.reply(id, phase),
                };
                let (placed, lift) = store.lift(request, &mut placements)?;
                let addition = if let Some(direct) = deposit {
                    let dest = direct.destination();
                    next.insert_into_bag(dest.bag, placed.garment.clone())?;
                    dest.addition(id, placed.garment.item())
                        .map_err(|_| Error::Field)?
                        .into()
                } else {
                    next.insert(placed.garment.clone())?;
                    root_addition(&placed.garment)?
                };
                replies.push(lift.removal.clone());
                replies.push(addition);
                replies.push(phases(Phase::Done(millis))?.into());
                (
                    phases(Phase::Accepted(millis))?.into(),
                    Some(Transfer::Pickup(lift)),
                )
            }
            Operation::Relocate {
                source,
                destination,
            } => {
                let mut edit = store.station_change(self.event.session, source, item, None)?;
                let from = stationary::target(source);
                let (to, addition, peer) = match destination {
                    Destination::Slot(key) => {
                        let dest = store.station_change(
                            self.event.session,
                            key,
                            item,
                            Some(edit.moved.clone()),
                        )?;
                        (
                            stationary::target(key),
                            dest.update.body.clone(),
                            WorldChange::Slot(Box::new(dest)),
                        )
                    }
                    Destination::Floor(square) => {
                        let placed = Self::stage_drop(
                            self.event.session,
                            store,
                            square,
                            edit.moved.clone(),
                            reserved,
                            hours,
                        )?;
                        let peer = WorldChange::Drop(placed.row.clone());
                        let addition = placed.body.clone();
                        placements.push(placed);
                        (
                            Container::Floor([square.x, square.y, i32::from(square.z)]),
                            addition,
                            peer,
                        )
                    }
                };
                edit.peer = Some(peer);
                let status = |phase| {
                    encode(Packet::Transfer {
                        action,
                        phase,
                        actor: Actor::Online(id),
                        item,
                        from,
                        to,
                    })
                };
                replies.extend([
                    edit.update.body.clone(),
                    addition,
                    status(Phase::Done(millis))?,
                ]);
                (
                    status(Phase::Accepted(millis))?,
                    Some(Transfer::Stationary(Arc::new(edit))),
                )
            }
            Operation::Drop { square, bag } => {
                let garment = if let Some(request) = bag {
                    next.take_from_bag(request.bag, item)?
                } else {
                    next.take(item)?
                };
                let placed =
                    Self::stage_drop(self.event.session, store, square, garment, reserved, hours)?;
                let row = placed.row.clone();
                let actor = Actor::Online(id);
                let from = Container::Inventory(actor);
                let to = Container::Floor([square.x, square.y, i32::from(square.z)]);
                let transfer = |phase| {
                    if let Some(request) = bag {
                        return request.reply(id, phase).map(Body::from);
                    }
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
                replies.push(match bag {
                    Some(request) => request.removal(id)?.into(),
                    None => encode(Packet::Remove { target: from, item })?,
                });
                replies.push(placed.body.clone());
                replies.push(transfer(Phase::Done(millis))?);
                placements.push(placed);
                (accept, Some(Transfer::Drop(row)))
            }
        };
        let clothing = if next.worn(item) != inventory.worn(item) {
            Some(next.sync_clothing(id)?.into())
        } else {
            None
        };
        let hands = if next.hand_ids() != inventory.hand_ids()
            || (clothing.is_some() && inventory.worn(item))
        {
            Some((
                next.sync_hands(id)?.into(),
                next.sync_public_hands(id)?.into(),
            ))
        } else {
            None
        };
        let visuals = clothing
            .as_ref()
            .map(|_| next.sync_visuals(id).map(Body::from))
            .transpose()?;
        let appearance = clothing.as_ref().map(|_| next.appearance()).transpose()?;
        Ok((
            accept,
            Pending {
                event: self.event,
                reference: Some(action),
                deadline: Instant::now() + duration,
                next,
                appearance,
                clothing,
                visuals,
                hands,
                transaction: self.kind.transaction(),
                replies: Replies::Items(replies),
                transfer,
                placements,
                result: None,
            },
        ))
    }
}
/// Maintains dense insertion indices per square and ordered updates per recipient.
impl Store {
    /// Checks both endpoints of a proposed transfer by `session`.
    ///
    /// Returns the number of already reserved floor insertions. The mandatory
    /// `item` and `square` can be accompanied by `second` and `other_square`.
    ///
    /// # Errors
    ///
    /// Rejects incomplete disclosure or another operation claiming any endpoint.
    fn check_reservations(
        &self,
        session: SessionId,
        item: ItemId,
        square: Square,
        second: Option<ItemId>,
        other_square: Option<Square>,
    ) -> Result<usize, Error> {
        if self.loading.contains_key(&session) {
            return Err(Error::Field);
        }
        let mut reserved = 0;
        for other in self.pending.values().filter_map(|p| p.transfer.as_ref()) {
            if other.claims(item)
                || second.is_some_and(|id| other.claims(id))
                || other.reserves(square)
                || other_square.is_some_and(|s| other.reserves(s))
            {
                return Err(Error::Field);
            }
            reserved += usize::from(other.creates_drop());
        }
        Ok(reserved)
    }

    /// Returns whether an inventory action or transfer reserves `session`.
    pub(super) fn has_pending(&self, session: SessionId) -> bool {
        self.pending.contains_key(&session) || self.settlements.contains(&session)
    }

    /// Reports whether this world has an authoritative item catalog.
    pub(super) fn trading_ready(&self) -> bool {
        self.definitions.is_some()
    }

    /// Resolves `request` and stages the shifted square suffix in `placements`.
    ///
    /// Returns the authoritative item and the exact database and wire removal.
    ///
    /// # Errors
    ///
    /// Rejects missing or mismatched placements and invalid indices. The caller
    /// discards any staged suffix on failure.
    fn lift(
        &self,
        request: Pickup,
        placements: &mut Vec<Placed>,
    ) -> Result<(&Placed, Lift), Error> {
        let square = request.square;
        let mut entries = self.square(square).enumerate();
        let (index, placed) = entries
            .find(|(_, d)| d.row.item == request.item)
            .ok_or(Error::Index)?;
        for (later, entry) in entries {
            placements.push(entry.shifted(later - 1)?);
        }
        let removal = Response::RemoveItem(Object {
            square,
            index: i16::try_from(index).map_err(|_| Error::Index)?,
        })
        .encode()?
        .into();
        Ok((
            placed,
            Lift {
                source: placed.row.clone(),
                removal,
            },
        ))
    }

    /// Iterates over items on `square` in the same order used by SQLite and the client.
    fn square(&self, square: Square) -> impl Iterator<Item = &Placed> {
        self.chunks
            .get(&chunk(square))
            .into_iter()
            .flatten()
            .filter(move |entry| entry.row.square == square)
    }

    /// Queues a shared ground `body` for `session`, retiring `member` on overflow.
    ///
    /// Removal must follow every earlier insertion, even during paced chunk loading.
    fn enqueue(
        loading: &mut HashMap<SessionId, VecDeque<Body>>,
        session: SessionId,
        member: &mut Presence,
        body: Body,
    ) {
        let queue = loading.entry(session).or_default();
        if queue.len() >= MAX_WORLD_DROPS {
            if member.changes.take().is_some() {
                tracing::debug!(
                    client_id = session.0,
                    queued = queue.len(),
                    "closing slow floor observer"
                );
            }
        } else {
            queue.push_back(body);
        }
    }

    /// Schedules `entry` once for `member` or flushes changes missed outside the window.
    fn announce(
        viewers: &mut HashMap<ItemId, HashSet<SessionId>>,
        loading: &mut HashMap<SessionId, VecDeque<Body>>,
        deferred: &mut HashMap<(ItemId, SessionId), Vec<BagChange>>,
        session: SessionId,
        member: &mut Presence,
        entry: &Placed,
    ) {
        if member.known_items.insert(entry.row.item) {
            viewers.entry(entry.row.item).or_default().insert(session);
            Self::enqueue(loading, session, member, entry.body.clone());
        } else if let Some(changes) = deferred.remove(&(entry.row.item, session)) {
            for change in changes {
                Self::enqueue(loading, session, member, change.body);
            }
        }
    }
}

/// Durable item transfers coordinated by the tick.
impl Hub {
    /// Indexes the validated `drops` read before the first tick.
    pub(in crate::udp) fn restore(&mut self, drops: Vec<(FloorDrop, Clothing)>) {
        for (drop, garment) in drops {
            self.items.viewers.entry(drop.item).or_default();
            self.items
                .chunks
                .entry(chunk(drop.square))
                .or_default()
                .push(Placed::new(Arc::new(drop), garment));
        }
    }

    /// Schedules persisted items and window changes at publication and on chunk crossings.
    ///
    /// The previous position of `session` is `old`, absent at publication.
    /// No client request is needed for the initial window. On movement only
    /// chunks entering the window can contribute new items.
    pub(super) fn visible_floor(&mut self, session: SessionId, old: Option<[f32; 3]>) {
        self.visible_cartons(session, old);
        if self.items.approaching.contains_key(&session) {
            self.approach(session, Instant::now());
        }
        if self.items.chunks.is_empty() && self.windows.is_empty() && !self.vehicles.has_wrecks() {
            return;
        }
        let Some(member) = self.members.get_mut(&session) else {
            return;
        };
        let [cx, cy] = floor_center(member.position);
        let previous = old.map(floor_center);
        if previous == Some([cx, cy]) {
            return;
        }
        let radius = i32::from((member.width / 2).min(6));
        let before = member.known_items.len();
        for x in cx - radius..=cx + radius {
            for y in cy - radius..=cy + radius {
                if previous
                    .is_some_and(|[px, py]| (px - x).abs() <= radius && (py - y).abs() <= radius)
                {
                    continue;
                }
                self.windows.schedule(session, [x, y]);
                for (id, _, _) in self.vehicles.wrecks_at([x, y]) {
                    if !member.schedule_wreck(id) {
                        return;
                    }
                }
                if let Some(entries) = self.items.chunks.get(&[x, y]) {
                    for entry in entries {
                        Store::announce(
                            &mut self.items.viewers,
                            &mut self.items.loading,
                            &mut self.items.deferred,
                            session,
                            member,
                            entry,
                        );
                    }
                }
            }
        }
        if old.is_none() && member.known_items.len() > before {
            tracing::debug!(
                client_id = session.0,
                placements = member.known_items.len() - before,
                "scheduled persisted floor items on entry"
            );
        }
    }

    /// Schedules visible items once and replays window changes from requested `chunks` for `session`.
    pub(super) fn floor_for(&mut self, session: SessionId, chunks: &[[i16; 2]]) {
        if self.items.chunks.is_empty() && !self.windows.has_snapshots() {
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
            let radius = f32::from(member.width / 2 + 1);
            if (f32::from(*x) - (member.position[0] / 8.0).floor()).abs() > radius
                || (f32::from(*y) - (member.position[1] / 8.0).floor()).abs() > radius
            {
                continue;
            }
            self.windows.schedule_request(session, key);
            let Some(entries) = self.items.chunks.get(&key) else {
                continue;
            };
            for entry in entries {
                Store::announce(
                    &mut self.items.viewers,
                    &mut self.items.loading,
                    &mut self.items.deferred,
                    session,
                    member,
                    entry,
                );
            }
        }
    }

    /// Cancels an unsubmitted operation for `from`, optionally matching `reference`.
    pub(super) fn cancel_item(&mut self, from: SessionId, reference: Option<ActionId>) {
        if reference.is_none() {
            self.items.missed.remove(&from);
            self.items.loading.remove(&from);
            if let Some(member) = self.members.get(&from) {
                for id in &member.known_items {
                    self.items.deferred.remove(&(*id, from));
                    if let Some(viewers) = self.items.viewers.get_mut(id) {
                        viewers.remove(&from);
                    }
                }
            }
        }
        if self.items.pending.get(&from).is_some_and(|p| {
            p.result.is_none()
                && reference.is_none_or(|id| !p.transaction && p.reference == Some(id))
        }) && let Some(pending) = self.items.pending.remove(&from)
        {
            tracing::debug!(
                client_id = from.0,
                action = ?pending.event.action,
                reason = if reference.is_some() { "client request" } else { "departure" },
                "pending inventory action cancelled"
            );
            if matches!(pending.transfer, Some(Transfer::Carton(_)))
                && let Some(actor) = self.members.get_mut(&from)
            {
                actor.completed[0] = pending.reference;
            }
            self.events.emit(Notice::Cancelled(pending.event));
        }
        if reference.is_none() {
            self.release_stations(from);
        }
    }

    /// Refreshes the saved human visual for observers of `from` on an exact echo.
    ///
    /// The client `body` never supplies a replacement appearance or OnlineID.
    /// A veto leaves the owner's model and every observer unchanged.
    ///
    /// # Errors
    ///
    /// Rejects missing or stale inventory, malformed reports, visual changes
    /// and unencodable server snapshots before queuing any messages.
    pub(super) fn human_report(&self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let saved = inventory.human_visual()?;
        let expected = Packet::HumanVisual {
            actor: Actor::Primary,
            visual: saved,
        };
        if Packet::decode(body, Source::Client).map_err(|_| Error::Field)? != expected {
            return Err(Error::Field);
        }
        self.events.run(
            Event {
                session: from,
                action: Action::Appearance,
            },
            || {
                let refresh = Packet::HumanVisual {
                    actor: Actor::Online(actor.id),
                    visual: saved,
                }
                .encode()
                .map_err(|_| Error::Field)?;
                self.nearby(from, actor.id, refresh, Mode::Reliable);
                Ok(())
            },
        )
    }

    /// Checks the worn projection reported in `body` by generation `from`.
    ///
    /// Only a committed inventory can supply the correction. Neither a client
    /// report nor a pending transfer can create an item, change its condition
    /// or decide another equipment action.
    ///
    /// # Errors
    ///
    /// Rejects stale generations, unsupported reports and unavailable delivery.
    pub(super) fn layer_report(&self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        if !inventory.matches_worn_report(body)? && !self.items.has_pending(from) {
            actor.mailbox.restore_layers(inventory, actor.id)?;
            tracing::debug!(client_id = from.0, "queued private clothing correction");
        }
        Ok(())
    }

    /// Accepts only an echo of existing hands from `from`. A divergent
    /// `body` receives one rate-limited, private correction without a decision.
    ///
    /// # Errors
    ///
    /// Rejects expired sessions, malformed reports and failed corrections.
    pub(super) fn hand_report(&self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let Hands::Report {
            assigned,
            primary,
            secondary,
        } = Hands::decode(body, Source::Client).map_err(|_| Error::Field)?
        else {
            return Err(Error::Message);
        };
        if assigned && [primary, secondary] != inventory.hand_ids() && !self.items.has_pending(from)
        {
            tracing::debug!(client_id = from.0, "correcting divergent hand report");
            if !actor
                .mailbox
                .inventory(inventory.sync_hands(actor.id)?.into(), 0)
            {
                return Err(Error::Length);
            }
        }
        Ok(())
    }

    /// Ends a failed inventory request from the current generation `from`.
    ///
    /// Only a complete, structurally valid timed request in `body` can get
    /// a private timed refusal. Never disturb an active reference or the
    /// client-side wait that can complete and cancel in the same datagram.
    pub(in crate::udp) fn decline_request(&mut self, from: SessionId, body: &[u8]) {
        if !body.starts_with(&[0x86, 0, 122]) {
            self.decline_transfer(from, body);
            return;
        }
        let Some(actor) = self.members.get_mut(&from) else {
            return;
        };
        let (action, kind, world_action) = match Packet::decode(body, Source::Client) {
            Ok(packet @ Packet::TimedRequest { action, kind, .. }) => {
                let (Ok(object), Ok(plow)) =
                    (packet.object_action(actor.id), packet.plow_action(actor.id))
                else {
                    return;
                };
                let engine = matches!(kind, "ISStartVehicleEngine" | "ISShutOffVehicleEngine");
                if engine
                    && !protocol::vehicles::ignition::Request::decode(body)
                        .is_ok_and(|r| r.actor == actor.id)
                {
                    return;
                }
                (action, kind, object.is_some() || plow.is_some() || engine)
            }
            Err(_) if let Ok(lock) = protocol::vehicles::doors::LockRequest::decode(body) => {
                if lock.actor != actor.id {
                    return;
                }
                (
                    lock.action,
                    if lock.locked {
                        "ISLockVehicleDoor"
                    } else {
                        "ISUnlockVehicleDoor"
                    },
                    true,
                )
            }
            Err(_) if let Ok(panel) = protocol::vehicles::doors::PanelRequest::decode(body) => {
                if panel.actor != actor.id {
                    return;
                }
                (
                    panel.action,
                    if panel.open {
                        "ISOpenVehicleDoor"
                    } else {
                        "ISCloseVehicleDoor"
                    },
                    true,
                )
            }
            Err(_) if let Ok(door) = protocol::vehicles::doors::PassengerRequest::decode(body) => {
                if door.actor != actor.id {
                    return;
                }
                (
                    door.action,
                    if door.open {
                        "ISOpenVehicleDoor"
                    } else {
                        "ISCloseVehicleDoor"
                    },
                    true,
                )
            }
            Err(_) => {
                use protocol::vehicles::doors::{Operation, Request};
                let Ok(door) = Request::decode(body) else {
                    return;
                };
                if door.actor != actor.id {
                    return;
                }
                let kind = match door.operation {
                    Operation::UnlockTrunk => "ISUnlockVehicleDoor",
                    Operation::Open(_) => "ISOpenVehicleDoor",
                    Operation::Close(_) => "ISCloseVehicleDoor",
                };
                (door.action, kind, true)
            }
            _ => return,
        };
        if kind == "ISWaitWhileGettingUp"
            || actor.inventory.is_none()
            || !fresh(actor, action, false)
            || (world_action && self.windows.timed(from))
            || self
                .items
                .pending
                .get(&from)
                .is_some_and(|p| !p.transaction && (p.reference == Some(action) || world_action))
            || !actor.mailbox.admit_refusal()
        {
            return;
        }
        // Only a verified table and actor may advance the timed reference.
        // A pending action keeps its claim until completion or cancellation.
        if world_action {
            actor.completed[0] = Some(action);
        }
        tracing::debug!(
            client_id = from.0,
            reference = action.0,
            action = self.action_names.label(kind),
            "declined timed request"
        );
        if Self::refuse(actor, action, false).is_err() {
            tracing::debug!(
                client_id = from.0,
                reference = action.0,
                "closing session after failed timed refusal"
            );
            actor.changes = None;
        }
    }

    /// Ends a failed primary-slot ID 120 request for `from` after dispatch.
    ///
    /// The request header of `body` suffices to correlate a refusal. Never
    /// reflect a cancel, a malformed header or an active or completed ID.
    /// No client-provided endpoint is interpreted or used to change state.
    fn decline_transfer(&mut self, from: SessionId, body: &[u8]) {
        let [
            0x86,
            0,
            120,
            reference @ 1..=255,
            1,
            0,
            0,
            0,
            0,
            0,
            1..=32,
            _,
            _,
            _,
            _,
            _,
            _,
            _,
            ..,
        ] = body
        else {
            return;
        };
        let id = ActionId(*reference);
        let Some(actor) = self.members.get_mut(&from) else {
            return;
        };
        if actor.inventory.is_none()
            || actor.completed[1] == Some(id)
            || self
                .items
                .pending
                .get(&from)
                .is_some_and(|p| p.transaction && p.reference == Some(id))
            || !actor.mailbox.admit_refusal()
        {
            return;
        }
        let delivered = Self::refuse(actor, id, true).is_ok();
        tracing::debug!(
            client_id = from.0,
            transaction = id.0,
            length = body.len(),
            delivered,
            "declined invalid or unsupported item transfer"
        );
    }

    /// Checks `body` and reserves a single operation for `from`.
    ///
    /// # Errors
    ///
    /// Rejects invalid requests, conflicting operations, invalid policy edits
    /// and exhausted response queues before the change can be applied.
    pub(super) fn item_action(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        if let Ok(reference) = transfer_rejection(body) {
            if self.items.pending.get(&from).is_some_and(|p| {
                p.transaction && p.reference == Some(reference) && p.result.is_none()
            }) && let Some(pending) = self.items.pending.remove(&from)
            {
                tracing::debug!(client_id = from.0, action = ?pending.event.action, "client cancelled transfer");
                self.events.emit(Notice::Cancelled(pending.event));
            }
            return Ok(());
        }
        if body.starts_with(&[0x86, 0, 121]) {
            let Packet::Cancel(reference) =
                Packet::decode(body, Source::Client).map_err(|_| Error::Field)?
            else {
                return Err(Error::Message);
            };
            self.cancel_window(from, reference);
            self.cancel_item(from, Some(reference));
            return Ok(());
        }
        let actor = self.members.get_mut(&from).ok_or(Error::Index)?;
        if let Ok(request) = protocol::construction::Request::decode(body, actor.id) {
            return self.construction(from, request);
        }
        if self.items.has_pending(from) || self.windows.timed(from) {
            return Err(Error::Field);
        }
        if let Ok(ignition) = protocol::vehicles::ignition::Request::decode(body) {
            return self.ignition(from, Some(ignition));
        }
        if body.get(7..26) == Some(b"\x00\x11ISOpenVehicleDoor")
            || body.get(7..27) == Some(b"\x00\x12ISCloseVehicleDoor")
            || body.get(7..26) == Some(b"\x00\x11ISLockVehicleDoor")
            || body.get(7..28) == Some(b"\x00\x13ISUnlockVehicleDoor")
        {
            return self.sedan_door(from, body);
        }
        if body.get(7..26) == Some(b"\x00\x11ISOpenCloseWindow")
            || body.get(7..27) == Some(b"\x00\x12ISOpenCloseCurtain")
        {
            return self.open_control(from, body);
        }
        if body.get(7..22) == Some(b"\x00\x0dISSmashWindow") {
            return self.timed_window(from, body);
        }
        if body.get(7..23) == Some(b"\x00\x0eISApplyBandage") {
            return self.bandage(from, body);
        }
        if body.get(7..26) == Some(b"\x00\x11ISMoveablesAction") {
            return self.furniture_action(from, body);
        }
        if body.get(7..26) == Some(b"\x00\x11ISHandcraftAction") {
            return self.handcraft(from, body);
        }
        let request = Proposal::read(from, actor, &self.windows, body)?;
        let cargo = if let Operation::Cargo(route) = request.kind {
            if !self.sedan.as_ref().is_some_and(|car| {
                car.cargo_access(from, actor, route)
                    && car.cargo_clear(from, &self.windows, actor, route)
            }) || !self
                .index
                .contains_point(from, self.sedan.as_ref().ok_or(Error::Index)?.position())
            {
                return Err(Error::Field);
            }
            true
        } else {
            false
        };
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let mut duration = request.initial_duration(inventory, &self.items)?;
        // Validate resources and prepare the proposed change before any policy sees it.
        let original = duration;
        let staged = request.stage(inventory, &self.items, duration, self.items.hours)?;
        if !self
            .events
            .permits(request.event, Edit::Duration(&mut duration))
        {
            // A veto is final even when the owner cannot receive the refusal.
            actor.completed[usize::from(request.kind.transaction())] = Some(request.reference);
            tracing::debug!(
                client_id = from.0,
                action = ?request.event.action,
                "inventory action denied by policy"
            );
            return Self::refuse(actor, request.reference, request.kind.transaction());
        }
        // A two-entry selection owns one reference even if a policy proposes
        // an invalid duration or the acceptance cannot be queued.
        let consumed = cargo || matches!(request.event.action, Action::MovePair { .. });
        if consumed {
            actor.completed[1] = Some(request.reference);
        }
        let (accept, pending) = if duration == original {
            staged
        } else {
            match request.stage(inventory, &self.items, duration, self.items.hours) {
                Ok(candidate) => candidate,
                Err(error) => {
                    self.events.emit(Notice::Rejected(request.event));
                    if consumed {
                        return Self::refuse(actor, request.reference, true);
                    }
                    return Err(error);
                }
            }
        };
        if !actor.mailbox.inventory(accept, 1) {
            self.events.emit(Notice::Rejected(request.event));
            return Err(Error::Length);
        }
        // A client cancellation, range loss or rollback must never reopen
        // the reference of an accepted transaction for a second decision.
        if pending.transaction {
            actor.completed[1] = Some(request.reference);
        }
        self.items.pending.insert(from, pending);
        self.events.emit(Notice::Started(request.event, duration));
        Ok(())
    }

    /// Applies a duration-only policy to a fully staged timed item operation.
    ///
    /// The authenticated `session` and fresh `reference` identify `prepared`.
    /// The `original` duration determines its initial deadline and acceptance.
    /// Consume the reference even on cancellation or a known failure.
    ///
    /// # Errors
    ///
    /// Rejects stale sessions, encoding failures or an exhausted reply queue.
    fn approve_timed(
        &mut self,
        session: SessionId,
        reference: ActionId,
        original: Duration,
        prepared: Result<(Body, Pending), Error>,
    ) -> Result<(), Error> {
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        let (accept, mut pending) = match prepared {
            Ok(change) => change,
            Err(error) => {
                actor.completed[0] = Some(reference);
                tracing::debug!(
                    client_id = session.0,
                    action = reference.0,
                    ?error,
                    "declined timed item operation"
                );
                return Self::refuse(actor, reference, false);
            }
        };
        let event = pending.event;
        let build = matches!(event.action, Action::Construction { build: true, .. });
        let mut duration = original;
        let permitted = self.events.permits(event, Edit::Duration(&mut duration));
        actor.completed[0] = Some(reference);
        if !permitted {
            return building::decline(actor, reference, build);
        }
        let accept = if duration == original {
            accept
        } else {
            if !(Duration::from_millis(10)..=Duration::from_secs(30)).contains(&duration)
                || !duration.subsec_nanos().is_multiple_of(1_000_000)
            {
                self.events.emit(Notice::Rejected(event));
                return building::decline(actor, reference, build);
            }
            pending.deadline = Instant::now() + duration;
            building::accept(actor, reference, duration, build)?
        };
        if !actor.mailbox.inventory(accept, 1) {
            self.events.emit(Notice::Rejected(event));
            return Err(Error::Length);
        }
        self.items.pending.insert(session, pending);
        self.events.emit(Notice::Started(event, duration));
        Ok(())
    }

    /// Waits for submitted jobs during shutdown after all departures have run.
    ///
    /// Each worker response produces one durable outcome even after the
    /// session has left. Unsubmitted actions have no effects to publish.
    pub(in crate::udp) async fn drain_items(&mut self) {
        self.drain_stations().await;
        while let Some(session) = self.items.pending.keys().next().copied() {
            if let Some(mut pending) = self.items.pending.remove(&session) {
                if let Some(result) = pending.result.take() {
                    let committed = result.await.ok();
                    self.finish_item(session, pending, committed);
                } else {
                    self.events.emit(Notice::Cancelled(pending.event));
                }
            }
        }
    }

    /// Captures the departing `player` clock for this published `session`.
    ///
    /// Admission without a published inventory has no survival time to save.
    pub(in crate::udp) fn final_clock(
        &self,
        player: PlayerId,
        session: SessionId,
    ) -> Option<profiles::Survival> {
        let actor = self.members.get(&session)?;
        let (owner, _) = actor.inventory.as_ref()?;
        if *owner != player {
            return None;
        }
        Some(profiles::Survival {
            hours: actor.lived(self.elapsed),
            definitions: self.items.definitions.clone()?,
        })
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
        self.charge_lights(elapsed);
        self.load_stations(jobs, reset);
        let now = Instant::now();
        let mut finished = Vec::new();
        let mut delayed = 0usize;
        let mut oldest = Duration::ZERO;
        let invalid_edits: HashSet<_> = self
            .items
            .pending
            .iter()
            .filter_map(|(&session, p)| {
                if let Some(Transfer::Construction(edit)) = &p.transfer
                    && p.result.is_none()
                    && p.deadline <= now
                    && !edit.current(self, session)
                {
                    return Some(session);
                }
                None
            })
            .collect();
        for (&session, pending) in &mut self.items.pending {
            if let Some(result) = &mut pending.result {
                match result.try_recv() {
                    Ok(ok) => finished.push((session, Some(ok))),
                    Err(oneshot::error::TryRecvError::Empty) => {}
                    Err(oneshot::error::TryRecvError::Closed) => finished.push((session, None)),
                }
                continue;
            }
            if now < pending.deadline {
                continue;
            }
            let Some(actor) = self.members.get(&session) else {
                finished.push((session, Some(false)));
                continue;
            };
            let Some((player, current)) = &actor.inventory else {
                finished.push((session, Some(false)));
                continue;
            };
            if let Action::Craft { recipe, item, .. } = pending.event.action
                && !recipe.accepts(current, item)
            {
                finished.push((session, Some(false)));
                continue;
            }
            if let Action::DropHeld { item, hand, square } = pending.event.action
                && !held::current(actor, square, hand, item)
            {
                finished.push((session, Some(false)));
                continue;
            }
            if let Action::StepOnGlass { square, .. } = pending.event.action
                && glass::contact(actor, &self.windows) != Some(square)
            {
                finished.push((session, Some(false)));
                continue;
            }
            if pending
                .transfer
                .as_ref()
                .is_some_and(|d| if let Transfer::Construction(_) = d {
                    invalid_edits.contains(&session)
                } else if let Transfer::Cargo(edit) = d {
                    !self.sedan.as_ref().is_some_and(|car| car.cargo_access(session, actor, edit.request) && car.cargo_clear(session, &self.windows, actor, edit.request)
                        && self.index.contains_point(session, car.position()))
                } else { !reachable(&self.windows,actor.position, d.reservation().0)
                || matches!(d,Transfer::Stationary(edit) if !edit.current(&self.items.stations,session,actor,&self.windows))
                || matches!(d,Transfer::Carton(edit) if self.windows.reserves_landing(edit.square)
                    || (matches!(edit.after.location,world::furniture::Location::Placed(_))
                    && (self.windows.has_glass(edit.square) || cartons::blocked(&self.index,&self.members,edit.square)))) })
            {
                finished.push((session, Some(false)));
                continue;
            }
            let permit = match jobs.try_reserve() {
                Ok(permit) => permit,
                Err(mpsc::error::TrySendError::Full(_)) => {
                    delayed += 1;
                    oldest = oldest.max(now.saturating_duration_since(pending.deadline));
                    continue;
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    finished.push((session, Some(false)));
                    continue;
                }
            };
            if let Action::Craft { recipe, .. } = pending.event.action
                && let Err(error) = pending.stamp_craft(actor, recipe, elapsed)
            {
                tracing::debug!(client_id = session.0, %error, "craft history validation failed");
                finished.push((session, Some(false)));
                continue;
            }
            let (reply, result) = oneshot::channel();
            permit.send(Work::Inventory(Job {
                player: *player,
                reset,
                event: pending.event,
                previous: current.clone(),
                next: pending.next.clone(),
                transfer: pending.transfer.clone(),
                reply,
            }));
            pending.result = Some(result);
        }
        if oldest >= Duration::from_secs(1)
            && self.items.next_pressure_report.is_none_or(|at| now >= at)
        {
            tracing::warn!(
                delayed,
                oldest_ms = oldest.as_millis(),
                queue_capacity = jobs.max_capacity(),
                "database queue delaying inventory commits"
            );
            self.items.next_pressure_report = Some(now + Duration::from_secs(30));
        }
        for (session, ok) in finished {
            if let Some(pending) = self.items.pending.remove(&session) {
                let slots = match &pending.transfer {
                    Some(Transfer::Stationary(edit)) => {
                        [Some(edit.key), edit.destination().map(|dest| dest.key)]
                    }
                    _ => [None, None],
                };
                self.finish_item(session, pending, ok);
                for key in slots.into_iter().flatten() {
                    self.items.unload_station(key);
                }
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

    /// Announces the committed `drop` and any missing earlier slots to local viewers.
    ///
    /// The actor `session` receives its own placement in its ordered transfer sequence.
    fn publish_drop(&mut self, session: SessionId, drop: &FloorDrop) {
        let Store {
            chunks,
            viewers,
            loading,
            deferred,
            ..
        } = &mut self.items;
        let viewers_for_item = viewers.entry(drop.item).or_default();
        if let Some(owner) = self.members.get_mut(&session) {
            owner.known_items.insert(drop.item);
            viewers_for_item.insert(session);
        }
        let (Ok(x), Ok(y)) = (u16::try_from(drop.square.x), u16::try_from(drop.square.y)) else {
            tracing::error!(item_id = drop.item.0, square = ?drop.square, "invalid committed drop coordinates");
            return;
        };
        // The actor may have moved or left while SQLite was committing.
        for observer in self.index.observers_at([x, y]) {
            if observer == session {
                continue;
            }
            if let Some(member) = self.members.get_mut(&observer)
                && (in_floor_window(member, drop.square)
                    || ((member.position[0] - f32::from(x)).abs() < f32::from(member.width) * 4.0
                        && (member.position[1] - f32::from(y)).abs()
                            < f32::from(member.width) * 4.0))
                && let Some(entries) = chunks.get(&chunk(drop.square))
            {
                for entry in entries
                    .iter()
                    .filter(|entry| entry.row.square == drop.square)
                {
                    Store::announce(viewers, loading, deferred, observer, member, entry);
                }
            }
        }
    }

    /// Updates the committed `source` in place with `replacement`.
    ///
    /// Only known viewers need the public `change`. The acting `session` already
    /// receives it in transaction order. A later introduction uses the new snapshot.
    fn publish_ground_bag(
        &mut self,
        session: SessionId,
        source: &FloorDrop,
        replacement: Placed,
        change: BagChange,
    ) {
        let Store {
            chunks,
            viewers,
            loading,
            deferred,
            ..
        } = &mut self.items;
        let Some(entry) = chunks.get_mut(&chunk(source.square)).and_then(|entries| {
            entries
                .iter_mut()
                .find(|e| e.row.item == source.item && e.row.square == source.square)
        }) else {
            tracing::error!(client_id = session.0, bag_id = source.item.0, square = ?source.square,
                "reserved bag missing after inventory commit");
            return;
        };
        *entry = replacement;
        for &observer in viewers.get(&source.item).into_iter().flatten() {
            if observer == session {
                continue;
            }
            let Some(member) = self.members.get_mut(&observer) else {
                continue;
            };
            let key = (source.item, observer);
            if in_floor_window(member, source.square) {
                if let Some(changes) = deferred.remove(&key) {
                    for prior in changes {
                        Store::enqueue(loading, observer, member, prior.body);
                    }
                }
                Store::enqueue(loading, observer, member, change.body.clone());
            } else {
                let changes = deferred.entry(key).or_default();
                change.defer(changes);
                if changes.is_empty() {
                    deferred.remove(&key);
                }
            }
        }
    }

    /// Retires `source` and installs the prevalidated `shifted` suffix after commit.
    ///
    /// Only prior recipients can interpret the indexed `removal`. The actor
    /// `session` receives its own copy immediately before the inventory addition.
    fn publish_pickup(
        &mut self,
        session: SessionId,
        source: &FloorDrop,
        shifted: Vec<Placed>,
        removal: Body,
    ) {
        let key = chunk(source.square);
        if let Some(entries) = self.items.chunks.get_mut(&key) {
            let mut suffix = false;
            entries.retain(|entry| {
                if entry.row.square != source.square {
                    return true;
                }
                suffix |= entry.row.item == source.item;
                !suffix
            });
            entries.extend(shifted);
            if entries.is_empty() {
                self.items.chunks.remove(&key);
            }
        }
        if let Some(viewers) = self.items.viewers.remove(&source.item) {
            for observer in viewers {
                self.items.deferred.remove(&(source.item, observer));
                if let Some(member) = self.members.get_mut(&observer) {
                    member.known_items.remove(&source.item);
                    if observer != session {
                        Store::enqueue(&mut self.items.loading, observer, member, removal.clone());
                    }
                }
            }
        }
    }

    /// Sends the private refusal for `reference` using `actor`'s own identity.
    /// The `transaction` flag selects the independent ID 120 namespace.
    ///
    /// # Errors
    ///
    /// Rejects invalid identifiers or an exhausted delivery queue.
    pub(super) fn refuse(
        actor: &Presence,
        reference: ActionId,
        transaction: bool,
    ) -> Result<(), Error> {
        let body = if transaction {
            Body::from(reject_transfer(reference)?.as_slice())
        } else {
            Body::from(reject_action(reference, actor.id).map_err(|_| Error::Field)?)
        };
        actor
            .mailbox
            .inventory(body, 1)
            .then_some(())
            .ok_or(Error::Length)
    }

    /// Publishes `pending` for `session` on confirmed success. A missing
    /// `result` means the worker disappeared with an unknown commit state.
    fn finish_item(&mut self, session: SessionId, pending: Pending, result: Option<bool>) {
        if result != Some(true) {
            self.events.emit(Notice::Rejected(pending.event));
            if let Some(actor) = self.members.get_mut(&session) {
                if result.is_some()
                    && match (pending.reference, &pending.replies) {
                        (Some(id), _)
                            if matches!(
                                pending.event.action,
                                Action::Construction { build: true, .. }
                            ) =>
                        {
                            building::decline(actor, id, true).is_ok()
                        }
                        (Some(id), _) => Self::refuse(actor, id, pending.transaction).is_ok(),
                        (None, Replies::Placement(correction)) => correction
                            .as_ref()
                            .is_none_or(|body| actor.mailbox.private_reply(body.clone()).is_ok()),
                        (None, Replies::Light { correction, .. }) => {
                            actor.mailbox.inventory(correction.clone(), 1)
                        }
                        (None, Replies::Alarm { correction, .. }) => {
                            actor.mailbox.private_reply(correction.clone()).is_ok()
                        }
                        (None, _) if matches!(pending.event.action, Action::StepOnGlass { .. }) => {
                            true
                        }
                        (None, _) => held::correct(actor).is_ok(),
                    }
                {
                    if matches!(pending.transfer, Some(Transfer::Carton(_))) {
                        actor.completed[0] = pending.reference;
                    }
                    return;
                }
                tracing::debug!(
                    client_id = session.0,
                    action = ?pending.event.action,
                    "closing session to reload inventory after failed action"
                );
                actor.changes = None;
            }
            return;
        }
        let counter = usize::from(pending.transaction);
        match pending.transfer {
            Some(Transfer::Construction(edit)) => {
                self.windows
                    .edits
                    .publish(edit.square, edit.edit.after, &mut self.members);
            }
            Some(Transfer::Alarm(change)) => {
                if let Replies::Alarm { report, .. } = &pending.replies {
                    self.publish_floor_update(
                        session,
                        &change.before,
                        Placed::new(change.after.clone(), change.clock.clone()),
                        report,
                    );
                }
            }
            Some(Transfer::Placement(change)) => self.publish_floor_update(
                session,
                &change.before,
                Placed::new(change.after.clone(), change.item.clone()),
                &change.report,
            ),
            Some(Transfer::Carton(edit)) => self.publish_carton(session, &edit),
            Some(Transfer::Cargo(edit)) => self.publish_cargo(session, &edit),
            Some(Transfer::Stationary(edit)) => match &edit.peer {
                Some(WorldChange::Lift(lift)) => {
                    self.publish_pickup(
                        session,
                        &lift.source,
                        pending.placements,
                        lift.removal.clone(),
                    );
                    self.publish_stationary(session, &edit);
                }
                Some(WorldChange::Slot(dest)) => {
                    self.publish_stationary(session, &edit);
                    self.publish_stationary(session, dest);
                }
                Some(WorldChange::Drop(row)) => {
                    self.publish_stationary(session, &edit);
                    self.items
                        .chunks
                        .entry(chunk(row.square))
                        .or_default()
                        .extend(pending.placements);
                    self.publish_drop(session, row);
                }
                None => self.publish_stationary(session, &edit),
            },
            Some(Transfer::Drop(drop)) => {
                self.items
                    .chunks
                    .entry(chunk(drop.square))
                    .or_default()
                    .extend(pending.placements);
                self.publish_drop(session, &drop);
            }
            Some(Transfer::Pickup(Lift { source, removal })) => {
                self.publish_pickup(session, &source, pending.placements, removal);
            }
            Some(Transfer::GroundBag {
                source,
                replacement,
                contents,
                change,
                ..
            }) => {
                self.publish_ground_bag(
                    session,
                    &source,
                    Placed::new(replacement, contents),
                    change,
                );
            }
            None => {
                if let Some(actor) = self.members.get(&session) {
                    match &pending.replies {
                        Replies::Alarm { report, .. } => {
                            self.nearby(session, actor.id, report.to_vec(), Mode::Reliable)
                        }
                        Replies::Light { report, .. } => self.nearby(
                            session,
                            actor.id,
                            report.to_vec(),
                            Mode::Ordered(Channel(1)),
                        ),
                        _ => {}
                    }
                }
            }
        }
        if let Some(actor) = self.members.get_mut(&session)
            && let Some((_, inventory)) = &mut actor.inventory
        {
            if let Some(reference) = pending.reference {
                actor.completed[counter] = Some(reference);
            }
            *inventory = pending.next;
            if let Some(appearance) = pending.appearance {
                actor.appearance = appearance;
                actor.intro = None;
            }
            let id = actor.id;
            let mut delivered = true;
            if let Some(clothing) = &pending.clothing {
                delivered &= actor.mailbox.inventory(clothing.clone(), 0);
            }
            if let Some(visuals) = &pending.visuals {
                delivered &= actor.mailbox.inventory(visuals.clone(), 0);
            }
            if let Some((private, public)) = pending.hands {
                delivered &= actor.mailbox.inventory(private, 0);
                actor.hands.send_replace(Some(public));
            }
            match pending.replies {
                Replies::Placement(_) => {}
                Replies::Light { report, hands, .. } => {
                    delivered &= actor.mailbox.inventory(report, 1);
                    // Existing observers receive 143. Future feeds must start
                    // from the revised save, without a duplicate hand event.
                    actor.hands.send_if_modified(|cache| {
                        *cache = Some(hands);
                        false
                    });
                }
                Replies::Alarm { report, .. } => {
                    delivered &= actor.mailbox.private_reply(report).is_ok();
                }
                Replies::Items(bodies) => {
                    for body in bodies {
                        delivered &= actor.mailbox.inventory(body, 1);
                    }
                }
                Replies::Treatment(messages) => {
                    delivered &= actor.mailbox.committed_result(
                        inventory,
                        id,
                        &pending.event.action,
                        None,
                        messages,
                    );
                }
                Replies::Supplement { delta, ordered } => {
                    delivered &= actor.mailbox.committed_result(
                        inventory,
                        id,
                        &pending.event.action,
                        Some(delta),
                        ordered,
                    );
                }
            }
            if !delivered {
                tracing::debug!(
                    client_id = session.0, action = ?pending.event.action,
                    "inventory committed but delivery failed, closing session"
                );
                actor.changes = None;
            }
            for body in [pending.clothing, pending.visuals].into_iter().flatten() {
                self.nearby(session, id, body.to_vec(), Mode::Ordered(Channel(0)));
            }
        }
        self.recheck_trade(session);
        self.events.emit(Notice::Applied(pending.event));
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/udp/replication/items.rs"]
mod tests;
