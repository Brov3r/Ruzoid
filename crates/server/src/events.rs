//! Ordered decisions and read-only outcomes for trusted in-process handlers.
//!
//! Registration finishes before the two server owners share a registry.
//! Each owner calls handlers synchronously. An observer cannot resurrect an
//! action, obtain credentials or mutate the simulation through the registry.

use protocol::{
    cooperative::Medical,
    equipment::{ActionId, Hand, ItemId},
    objects::Square,
    social::ChatId,
};
use std::time::Duration;
use world::simulation::{PlayerId, SessionId};

/// One storage slot on a server-declared map object.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct StationKey {
    /// Validated location in the active world.
    pub(crate) square: Square,
    /// Nonnegative index in this square's object list.
    pub(crate) object: i16,
    /// Nonnegative container index on the object.
    pub(crate) index: i16,
}

/// An immutable endpoint resolved from the actor's current ownership tree.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Location {
    /// Storage on a previously disclosed map object.
    Stationary(
        /// Immutable position and both indices.
        StationKey,
    ),
    /// Installed, addressable storage in the current road car.
    Vehicle {
        /// Reset-local vehicle identity.
        vehicle: protocol::objects::VehicleId,
        /// Part ordinal in the installed vehicle script.
        part: i16,
    },
    /// Actor's root inventory.
    Inventory,
    /// Carried container with a verified direct membership change.
    Bag(
        /// Parent item ID, independent of the embedded container number.
        ItemId,
    ),
    /// Direct contents of a known world item, distinct from picking up the bag.
    GroundBag {
        /// Identity of the container that remains on the ground.
        bag: ItemId,
        /// Reserved location of that container.
        square: Square,
    },
    /// Nearby, reserved world square.
    Floor(
        /// Tile where one item appears or disappears.
        Square,
    ),
}

/// Driver switches that may be changed without a timed action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CarSignal {
    /// Brake pedal indication, independent of the physics sample.
    Brake,
    /// Dashboard light switch.
    Headlights,
    /// Momentary horn signal.
    Horn,
}

/// A validated action with immutable target and correlation data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    /// Set the heater switch and relative dial of the occupied vehicle.
    CarHeater {
        /// Implicit vehicle selected by current seat ownership.
        vehicle: protocol::objects::VehicleId,
        /// Validated dial and requested power.
        setting: protocol::vehicles::heater::Heater,
    },
    /// Change one dashboard indication for the current driver.
    CarSignal {
        /// Published vehicle instance selected from the driver's seat.
        vehicle: protocol::objects::VehicleId,
        /// Requested switch, without any client script or untyped arguments.
        signal: CarSignal,
        /// Whether the driver requested activation.
        on: bool,
    },
    /// Initiate an engine transition for the current driver.
    CarEngine {
        /// Immutable action reference, absent for ID 198.
        reference: Option<ActionId>,
        /// Published vehicle occupied by this driver.
        vehicle: protocol::objects::VehicleId,
        /// True for starting, false for manual shutdown.
        start: bool,
    },
    /// Lock or unlock the installed closed trunk lid.
    CarTrunkLock {
        /// Immutable timed action number.
        reference: ActionId,
        /// Published vehicle instance.
        vehicle: protocol::objects::VehicleId,
        /// Proposed state of the working lock.
        locked: bool,
    },
    /// Operate a stopped vehicle's hood or trunk lid from the outside.
    CarPanel {
        /// Immutable timed action number for the request.
        reference: ActionId,
        /// Published vehicle instance.
        vehicle: protocol::objects::VehicleId,
        /// Installed panel beside the actor.
        panel: protocol::vehicles::doors::Panel,
        /// Proposed open state, independent of any storage permissions.
        open: bool,
    },
    /// Toggle a validated passenger door on a published vehicle.
    CarDoor {
        /// Correlation reference of this timed action.
        reference: ActionId,
        /// Immutable world vehicle identity.
        vehicle: protocol::objects::VehicleId,
        /// Model seat associated with the selected part.
        seat: protocol::vehicles::seats::Seat,
        /// Requested door state.
        open: bool,
    },
    /// Enter or switch a validated vehicle seat.
    CarSeat(
        /// Vehicle and immutable source and destination ordinals.
        protocol::vehicles::seats::Change,
    ),
    /// Finish an authenticated passenger's named inside placement.
    CarInside(
        /// Vehicle and occupied place.
        protocol::vehicles::seats::Inside,
    ),
    /// Apply a physics update from the active driver.
    CarMotion {
        /// Published vehicle under this driver's control.
        vehicle: protocol::objects::VehicleId,
        /// Sample time in synchronized server milliseconds.
        time_ms: i64,
        /// Whether the owner used reliable delivery.
        reliable: bool,
    },
    /// Begin an approved client animation on a registered unlocked pane.
    WindowToggle {
        /// Timed action reference retained through the subsequent client report.
        reference: ActionId,
        /// Exact pane in the active reset.
        object: protocol::objects::Object,
        /// Required final state.
        open: bool,
    },
    /// Toggle a verified host-side curtain.
    Curtain {
        /// Timed action reference of this server-side transition.
        reference: ActionId,
        /// Exact curtain on the pane's host.
        object: protocol::objects::Object,
        /// Requested final state derived from the trusted save.
        open: bool,
    },
    /// Break a verified pane and optionally place glass in one durable transition.
    SmashWindow {
        /// Timed request identity, absent for a direct pair of reports.
        reference: Option<ActionId>,
        /// Ground-level pane at the registered square and object index.
        window: protocol::objects::Object,
        /// Eligible glass landing across the strike, absent when obstructed.
        glass: Option<Square>,
    },
    /// Create a faction for the authenticated primary account in this world.
    CreateFaction,
    /// Invite another online account to the authenticated founder's group.
    FactionInvite(
        /// Intended recipient generation.
        SessionId,
    ),
    /// Accept an outstanding offer addressed to the acting session.
    FactionAccept(
        /// Founder generation that issued the invitation.
        SessionId,
    ),
    /// Set a unique tag and color for the authenticated founder's group.
    FactionTag,
    /// Remove a non-owner, including voluntary departure.
    FactionRemoveMember(
        /// Validated account to release from the group.
        PlayerId,
    ),
    /// Transfer the group to an admitted member.
    FactionChangeOwner(
        /// Recipient generation held until submission.
        SessionId,
    ),
    /// Replace the display title under the original group identity.
    FactionChangeTitle,
    /// Change the acting survivor's public speech color.
    ChangeTextColor,
    /// Injure a bare foot on a verified glass landing.
    StepOnGlass {
        /// Ground square entered by the acting survivor.
        square: Square,
        /// Validated foot index in body-part order.
        part: u8,
    },
    /// Release a group and its associated chat grants.
    FactionDisband,
    /// Update the acting member's session preferences.
    FactionStats {
        /// Display the group tag with the character.
        show_tag: bool,
        /// Faction PvP preference reported by the member.
        pvp: bool,
    },
    /// Drop one held root item on the actor's current square.
    DropHeld {
        /// Owned root instance selected from the current hands.
        item: ItemId,
        /// Validated hand selection.
        hand: Hand,
        /// Approved ground-level destination.
        square: Square,
    },
    /// Publish or update an authenticated map icon with immutable ownership.
    MapSymbol(
        /// Exact command and assigned target where one already exists.
        protocol::symbols::Operation,
    ),
    /// Change a personal map author's visibility preference.
    AuthorVisibility {
        /// Verified session of the selected author.
        author: SessionId,
        /// Whether this account wants that author's symbols hidden.
        hidden: bool,
    },
    /// Change the opening of a known operable door.
    Door {
        /// Checked object address and index.
        object: protocol::objects::Object,
        /// Requested position of the leaf.
        open: bool,
    },
    /// Consume one charge at an eligible game-time boundary.
    UseCharge {
        /// Checked active flashlight instance.
        item: ItemId,
    },
    /// Adjust the pose of an introduced item without moving it to a new tile.
    PlaceItem {
        /// Durable world item identity.
        item: ItemId,
        /// Current accessible floor location.
        square: Square,
    },
    /// Change the activation of a held flashlight.
    ActivateItem {
        /// Owned root instance.
        item: ItemId,
        /// Requested power state.
        active: bool,
    },
    /// Set or silence a verified clock.
    AlarmClock {
        /// Authoritative clock instance.
        item: ItemId,
        /// Ground location, absent for a personal clock.
        square: Option<Square>,
        /// Whether the action silences a ringing clock.
        stop: bool,
    },
    /// Accept a live invitation and open the two inventories for offers.
    TradeAccept(
        /// Requester's current generation.
        SessionId,
    ),
    /// Change a single offered instance and invalidate both seals.
    TradeOffer {
        /// Counterparty bound to the active deal.
        peer: SessionId,
        /// Unworn, unequipped item from the actor's root inventory.
        item: ItemId,
        /// Addition when true, withdrawal otherwise.
        add: bool,
    },
    /// Set the actor's agreement to the current pair of offers.
    TradeSeal {
        /// Counterparty bound to the active deal.
        peer: SessionId,
        /// Whether the actor accepts these offers.
        sealed: bool,
    },
    /// Exchange the two sealed offers in a single transaction.
    TradeFinalize(
        /// Other owner's current generation.
        SessionId,
    ),
    /// Ask an eligible peer to open a trade invitation.
    TradeRequest(
        /// Target generation verified by the tick.
        SessionId,
    ),
    /// Withdraw a pending invitation or close an active exchange.
    TradeClose(
        /// Recipient generation of the original request.
        SessionId,
    ),
    /// Explicitly turn down another player's trade invitation.
    TradeReject(
        /// Original requester's generation.
        SessionId,
    ),
    /// Pick up or place an empty carton without changing its storage identity.
    Furniture {
        /// Correlation in the timed action namespace.
        reference: protocol::equipment::ActionId,
        /// Fixed base address across all placements.
        origin: world::furniture::Address,
        /// Validated source or placement tile.
        square: Square,
        /// Reserved or consumed root inventory instance.
        item: protocol::equipment::ItemId,
        /// True for conversion to an inventory item.
        pickup: bool,
    },
    /// First authorized disclosure of stationary contents to this generation.
    ContainerContents(
        /// Registered object and container on the current square.
        StationKey,
    ),
    /// Proposed display name on an already disclosed cardboard box.
    RenameCarton(
        /// Checked current location and compartment, fixed throughout dispatch.
        StationKey,
    ),
    /// Password verification succeeded, world transfer has yet to start.
    Admission(
        /// Database identity established by the account worker.
        PlayerId,
    ),
    /// Message on a channel whose membership was validated.
    Chat(
        /// Server-issued channel identity.
        ChatId,
    ),
    /// An authenticated player requested a private informational command reply.
    Command,
    /// An authenticated session requested a new conversation.
    Whisper(
        /// Intended partner, resolved before checking the policy.
        SessionId,
    ),
    /// Request a single crossing of a verified low fence or window.
    AllowClimb {
        /// Approved square at state entry.
        start: [i32; 3],
        /// Adjacent landing on the same level.
        end: [i32; 3],
        /// Exact pane ordinal or no object reference for a low fence.
        window: Option<i16>,
    },
    /// An observer-visible state transition.
    Animation,
    /// A refresh of a previously authorized human visual for current observers.
    Appearance,
    /// A refresh of the actor's three server-verified public skill levels.
    Perks,
    /// Request one timed transition to the opposite PvP safety mode.
    Safety {
        /// Intended protection after the toggle period completes.
        enabled: bool,
    },
    /// A known player-attached cue or a nearby standalone tile sound.
    Sound,
    /// A medical request or response with a resolved nearby peer.
    Medical {
        /// Whether the actor is requesting or accepting an examination.
        kind: Medical,
        /// Current generation of the nearby participant.
        peer: SessionId,
    },
    /// Decline a pending examination without granting access to the requester.
    MedicalDecline(
        /// Live generation of the original requester.
        SessionId,
    ),
    /// A consented, one-time read of a nearby survivor's medical summary.
    Inspection {
        /// The subject generation that granted access.
        subject: SessionId,
    },
    /// Apply a specific owned rag to an injured part of the acting survivor.
    Bandage {
        /// Timed action reference on this generation.
        reference: ActionId,
        /// Exact root inventory instance consumed on successful treatment.
        item: ItemId,
        /// Checked body part index in the actor's current medical record.
        part: u8,
    },
    /// Return a clean dressing from a previously treated injury.
    RemoveBandage {
        /// Timed action reference on this generation.
        reference: ActionId,
        /// Server-selected identity to reserve for the returned item.
        item: ItemId,
        /// Checked hand or forearm of the acting survivor.
        part: u8,
    },
    /// Edit one persistent edge and its inventory costs in a single transaction.
    Construction {
        /// Generation-local timed reference.
        reference: ActionId,
        /// Preserved authorized tool instance.
        tool: ItemId,
        /// Entity construction uses ID 123 instead of the legacy timed action.
        build: bool,
        /// New absolute shape or the removed object when the slot becomes empty.
        record: world::geometry::edits::Record,
        /// True when no replacement occupies the slot.
        cleared: bool,
    },
    /// Consume a single unequipped root input for a fixed handcraft recipe.
    Craft {
        /// Timed action reference on this generation.
        reference: ActionId,
        /// Authenticated inventory instance to consume.
        item: ItemId,
        /// Fixed recipe, including its validated output type and quantity.
        recipe: crate::profiles::Recipe,
    },
    /// Place one item in the requested hands, removing its worn layer if needed.
    Equip {
        /// Owned root instance, never an item supplied by a hand report.
        item: ItemId,
        /// Timed action reference on this generation.
        reference: ActionId,
        /// Final occupancy of the instance.
        hand: Hand,
    },
    /// Release all hands referencing one instance.
    Release {
        /// Current held instance.
        item: ItemId,
        /// Timed action reference on this generation.
        reference: ActionId,
    },
    /// One ownership change involving a carried or placed bag.
    Move {
        /// Instance moving with its complete subtree.
        item: ItemId,
        /// Transaction reference on this generation.
        reference: ActionId,
        /// True when this move also releases a worn or held root item.
        unequip: bool,
        /// Existing direct parent or floor square.
        from: Location,
        /// Authorized target independent of client-supplied contents.
        to: Location,
    },
    /// Two loose instances of one simple type moving under one decision.
    MovePair {
        /// Both instance IDs in the request's original order.
        items: [ItemId; 2],
        /// Shared transaction reference on this generation.
        reference: ActionId,
        /// Previously disclosed object and compartment.
        key: StationKey,
        /// True for a move out of the actor's root inventory.
        deposit: bool,
    },
    /// Remove an owned garment from its body location.
    Unequip {
        /// Item owned by this session.
        item: ItemId,
        /// Reference assigned by the requesting session.
        reference: ActionId,
    },
    /// Put an owned garment into its free body location.
    Wear {
        /// Unequipped item in the actor's current inventory.
        item: ItemId,
        /// Timed action reference on this generation.
        reference: ActionId,
    },
    /// Move a known loose item from a reachable square to the actor.
    Pickup {
        /// Server-owned floor instance reserved for this transfer.
        item: ItemId,
        /// Transaction reference on this generation.
        reference: ActionId,
        /// Immutable origin validated before dispatch and at the deadline.
        square: Square,
    },
    /// Place one unworn inventory instance on a nearby square.
    Drop {
        /// Item owned by this session.
        item: ItemId,
        /// Reference assigned by the requesting session.
        reference: ActionId,
        /// Validated destination that stays fixed until the transaction commits.
        square: Square,
    },
}

/// Immutable metadata passed by value. No endpoint or account secrets are exposed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Event {
    /// Authenticated generation, independent of the reusable online ID.
    pub(crate) session: SessionId,
    /// Trusted action and target.
    pub(crate) action: Action,
}

/// Only these values can be edited before execution. A borrow lasts for one callback.
pub(crate) enum Edit<'a> {
    /// Cancellation is the only permitted change.
    None,
    /// Normalized red, green and blue speech components.
    SpeechColor(
        /// Session color proposal validated again before publication.
        &'a mut [f32; 3],
    ),
    /// Chat text, a faction name or a carton label, rechecked against the action's own text limits.
    Text(
        /// Mutable proposal owned by the sender's action.
        &'a mut String,
    ),
    /// Duration of a timed action in server time, bounded again by its owner.
    Duration(
        /// Proposed completion delay.
        &'a mut Duration,
    ),
}

/// A single pre-action handler's result.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Decision {
    /// Continue with the current parameter values.
    Allow,
    /// End the chain without invoking the effect.
    Cancel,
}

/// Read-only notifications. No observer has a veto.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Notice {
    /// An acknowledged character became visible in the simulation.
    Joined(
        /// Live or departing generation.
        SessionId,
    ),
    /// A generation was removed and its subscriptions invalidated.
    Left(
        /// Live or departing generation.
        SessionId,
    ),
    /// A validated timed proposal has been accepted but is not yet durable.
    Started(
        /// Original immutable action metadata.
        Event,
        /// Final delay chosen by the owner after applying policies.
        Duration,
    ),
    /// The owner applied the action, including any required durable commit.
    Applied(
        /// Original immutable action metadata.
        Event,
    ),
    /// A listener or a subsequent client cancellation stopped an action.
    Cancelled(
        /// Original immutable action metadata.
        Event,
    ),
    /// The edited proposal failed validation or the operation failed.
    Rejected(
        /// Original immutable action metadata.
        Event,
    ),
}

/// One startup-registered synchronous policy, with smaller priorities first.
type Policy = fn(Event, &mut Edit<'_>) -> Decision;

/// Startup-only registration and allocation-free dispatch of events.
pub(crate) struct EventManager {
    /// Sorted before the registry is shared. Equal priorities preserve registration order.
    policies: Vec<(i16, Policy)>,
    /// Read-only callbacks in registration order.
    observers: Vec<fn(Notice)>,
}

/// Installs built-in policy and diagnostics at the registration boundary.
impl Default for EventManager {
    /// Keep moderation independent of the network decoder and redact all payloads.
    fn default() -> Self {
        let mut events = Self {
            policies: Vec::new(),
            observers: Vec::new(),
        };
        events.before(0, |_, edit| match edit {
            Edit::Text(text) if text.contains(['<', '>']) => Decision::Cancel,
            Edit::SpeechColor(rgb) if rgb.iter().any(|channel| !channel.is_finite()) => {
                Decision::Cancel
            }
            Edit::Duration(duration) if duration.is_zero() => Decision::Cancel,
            _ => Decision::Allow,
        });
        events.observe(|notice| tracing::trace!(?notice, "game event"));
        events
    }
}

/// One registry is shared by the UDP and tick owners without locking.
impl EventManager {
    /// Registers `policy` at `priority` after existing policies of equal priority.
    pub(crate) fn before(&mut self, priority: i16, policy: Policy) {
        let index = self.policies.partition_point(|(p, _)| *p <= priority);
        self.policies.insert(index, (priority, policy));
    }

    /// Registers `observer` to see final notifications without changing them.
    pub(crate) fn observe(&mut self, observer: fn(Notice)) {
        self.observers.push(observer)
    }

    /// Offers `edit` for `event` before any work and reports whether it may proceed.
    ///
    /// Cancellation emits its own notice. An allowed action's owner is responsible
    /// for the final outcome, including a failure during revalidation.
    pub(crate) fn permits(&self, event: Event, mut edit: Edit<'_>) -> bool {
        for (_, policy) in &self.policies {
            if policy(event, &mut edit) == Decision::Cancel {
                self.emit(Notice::Cancelled(event));
                return false;
            }
        }
        true
    }

    /// Delivers `notice` once to each observer without collecting return values.
    pub(crate) fn emit(&self, notice: Notice) {
        for observer in &self.observers {
            observer(notice);
        }
    }

    /// Executes synchronous `apply` after validation by the caller and the policies.
    ///
    /// `event` selects the operation, which has no editable fields. A cancellation
    /// returns success without running `apply`. The caller decides refusal semantics.
    ///
    /// # Errors
    ///
    /// Returns the original error of type `E` from `apply` after a rejection notice.
    pub(crate) fn run<E>(
        &self,
        event: Event,
        apply: impl FnOnce() -> Result<(), E>,
    ) -> Result<(), E> {
        if !self.permits(event, Edit::None) {
            return Ok(());
        }
        let result = apply();
        self.emit(if result.is_ok() {
            Notice::Applied(event)
        } else {
            Notice::Rejected(event)
        });
        result
    }
}

#[cfg(test)]
#[path = "../tests/unit/events.rs"]
mod tests;
