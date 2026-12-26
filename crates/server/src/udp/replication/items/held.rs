//! Immediate, reference-free hand drops using the inventory worker and floor reservations.

use super::*;
use protocol::reference::{
    self, Direction,
    Value::{I8, I16, I32, U8},
};

/// Resolves one unique root instance in `inventory` selected by `hand`.
///
/// A shared item is selected once. Two independent items require distinct
/// transfers and cannot be partially dropped by one request.
fn selected(inventory: &Inventory, hand: Hand) -> Option<ItemId> {
    let [primary, secondary] = inventory.hand_ids();
    let item = match hand {
        Hand::Primary => primary,
        Hand::Secondary => secondary,
        Hand::Both if primary.is_some() && secondary.is_some() && primary != secondary => None,
        Hand::Both => primary.or(secondary),
    }?;
    let owned = inventory.get(item)?;
    (!inventory.worn(item) && owned.carton_sprite().is_none()).then_some(item)
}

/// Checks whether `actor` still holds `item` in `hand` on the exact ground `square`.
pub(super) fn current(actor: &Presence, square: Square, hand: Hand, item: ItemId) -> bool {
    let (Ok(x), Ok(y)) = (u16::try_from(square.x), u16::try_from(square.y)) else {
        return false;
    };
    actor.changes.is_some()
        && square.z == 0
        && actor.position.map(f32::floor) == [f32::from(x), f32::from(y), 0.0]
        && actor
            .inventory
            .as_ref()
            .is_some_and(|(_, inventory)| selected(inventory, hand) == Some(item))
}

/// Restores `actor`'s authoritative hands after a locally predicted release.
///
/// # Errors
///
/// Rejects a missing inventory or unencodable report. A full queue ends
/// this generation so a reconnect can recover the authoritative snapshot.
pub(super) fn correct(actor: &mut Presence) -> Result<(), Error> {
    let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
    let report = inventory.sync_hands(actor.id)?;
    if !actor.mailbox.inventory(report.into(), 0) {
        actor.changes = None;
        return Err(Error::Length);
    }
    Ok(())
}

/// Stages a complete inventory reduction for one held `item` on `square`.
///
/// `session` and `actor` identify the current owner. The `hand` selector
/// is immutable. `store` supplies the current insertion index and clock.
///
/// # Errors
///
/// Rejects an invalid selection, movement, conflicting reservations,
/// unsupported items or a placement that cannot be encoded.
fn stage(
    store: &Store,
    session: SessionId,
    actor: &Presence,
    square: Square,
    hand: Hand,
    item: ItemId,
) -> Result<Pending, Error> {
    if !current(actor, square, hand, item) {
        return Err(Error::Index);
    }
    let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
    let reserved = store.check_reservations(session, item, square, None, None)?;
    let mut next = inventory.clone();
    let placement = Proposal::stage_drop(
        session,
        store,
        square,
        next.take(item)?,
        reserved,
        store.hours,
    )?;
    let hands = (
        next.sync_hands(actor.id)?.into(),
        next.sync_public_hands(actor.id)?.into(),
    );
    let removal = encode(Packet::Remove {
        target: Container::Inventory(Actor::Online(actor.id)),
        item,
    })?;
    Ok(Pending {
        event: Event {
            session,
            action: Action::DropHeld { item, hand, square },
        },
        reference: None,
        deadline: Instant::now(),
        next,
        appearance: None,
        clothing: None,
        visuals: None,
        hands: Some(hands),
        transaction: false,
        replies: Replies::Items(vec![removal, placement.body.clone()]),
        transfer: Some(Transfer::Drop(placement.row.clone())),
        placements: vec![placement],
        result: None,
    })
}

/// Resolves hand drops against the current simulation generation.
impl Hub {
    /// Handles one non-throwing primary-slot ID 33 `body` from `session`.
    ///
    /// The client supplies neither an instance ID nor an action reference.
    /// No acknowledgement or world notification is sent before commitment.
    ///
    /// # Errors
    ///
    /// Rejects stale sessions, malformed or throwing reports, missing
    /// ownership, conflicting operations and failed private corrections.
    pub(in crate::udp::replication) fn drop_held(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        if self.items.has_pending(session) || self.windows.timed(session) || actor.changes.is_none()
        {
            return Err(Error::Field);
        }
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let [I16(0), I32(x), I32(y), I8(z), U8(flags)] = fields.as_slice() else {
            return Err(Error::Message);
        };
        let hand = match flags {
            1 => Hand::Primary,
            2 => Hand::Secondary,
            3 => Hand::Both,
            _ => return Err(Error::Field),
        };
        let square = Square {
            x: *x,
            y: *y,
            z: *z,
        };
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let Some(item) = selected(inventory, hand) else {
            if hand == Hand::Both && inventory.hand_ids().iter().all(Option::is_some) {
                correct(actor)?;
            }
            return Err(Error::Field);
        };
        if self.windows.edits.occupied(square) {
            correct(actor)?;
            return Err(Error::Index);
        }
        let prepared = match stage(&self.items, session, actor, square, hand, item) {
            Ok(pending) => pending,
            Err(error) => {
                correct(actor)?;
                return Err(error);
            }
        };
        if !self.events.permits(prepared.event, Edit::None) {
            return correct(actor);
        }
        self.items.pending.insert(session, prepared);
        Ok(())
    }
}
