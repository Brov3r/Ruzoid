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

/// A validated action with immutable target and correlation data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    /// Create a faction for the authenticated primary account in this world.
    CreateFaction,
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
    /// An observer-visible state transition.
    Animation,
    /// A refresh of a previously authorized human visual for current observers.
    Appearance,
    /// A known player-attached cue or a nearby standalone tile sound.
    Sound,
    /// A medical request or response with a resolved nearby peer.
    Medical {
        /// Whether the actor is requesting or accepting an examination.
        kind: Medical,
        /// Current generation of the nearby participant.
        peer: SessionId,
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
