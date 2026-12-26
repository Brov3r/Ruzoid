//! Direct transfers between the active sedan and the current character's inventory.

use super::*;
use protocol::vehicles::car::MAX_CARGO_BYTES;

/// A validated change shared with the single SQLite owner.
pub(super) struct Change {
    /// Immutable slot, instance and direction.
    pub(super) request: VehicleTransfer,
    /// Full authoritative record being moved.
    pub(super) moved: Clothing,
    /// Definition set used by the storage worker to compare both inventories.
    pub(super) definitions: Arc<protocol::character::Definitions>,
    /// Entire committed slot after the proposed transfer.
    contents: Vec<Clothing>,
    /// Vehicle-only ID 125 or 126, with no private character data.
    delta: Body,
}

/// Resolves the installed part ordinal to a checked compartment index.
fn index(part: i16) -> Option<usize> {
    usize::try_from(part)
        .ok()?
        .checked_sub(1)
        .filter(|i| *i < 6)
}

/// Validates the nominal installed capacity in thousandths for `part` and `items`.
///
/// Only a single item in a previously empty seat can exceed the seat's usual capacity.
fn fits(part: i16, items: &[Clothing]) -> bool {
    let capacity = match part {
        1 => 55_000,
        2..=5 if items.len() == 1 => 50_000,
        2..=5 => 20_000,
        6 => 5_000,
        _ => return false,
    };
    items.len() <= 32
        && items
            .iter()
            .map(|v| u32::from(v.weight_milli()))
            .sum::<u32>()
            <= capacity
}

/// Bounds the total size and validates the six installed vehicle compartments.
impl Store {
    /// Checks the current seat for heavy luggage and active deposits.
    pub(in crate::udp::replication) fn seat_available(&self, seat: u8) -> bool {
        let part = i16::from(seat) + 2;
        let light = |items: &[Clothing]| {
            items
                .iter()
                .map(|v| u32::from(v.weight_milli()))
                .sum::<u32>()
                <= 5_000
        };
        (seat < 4)
            && self.cargo.get(usize::from(seat) + 1).is_some_and(|items|light(items))
            && !self.pending.values().any(|p| matches!(&p.transfer,Some(Transfer::Cargo(edit)) if edit.request.part == part && !light(&edit.contents)))
    }

    /// Returns the base transfer time for `request` and the current `inventory`.
    ///
    /// # Errors
    ///
    /// Rejects a missing direct child or an unsupported container.
    pub(super) fn cargo_duration(
        &self,
        inventory: &Inventory,
        request: VehicleTransfer,
    ) -> Result<Duration, Error> {
        let item = if request.deposit {
            inventory.get(request.item)
        } else {
            self.cargo
                .get(index(request.part).ok_or(Error::Index)?)
                .and_then(|items| items.iter().find(|item| item.id() == request.item))
        }
        .ok_or(Error::Index)?;
        Ok(Duration::from_millis(u64::from(
            item.weight_milli().clamp(10, 3000),
        )))
    }

    /// Prepares the claim and ordered owner messages for a single `request`.
    ///
    /// The active `session` owns `player`. Only `next` and `replies` change
    /// before the worker commits. Both receipts use the same `millis`.
    ///
    /// # Errors
    ///
    /// Rejects conflicts, invalid ownership, exhausted space and malformed records.
    /// Discard the candidate inventory and messages after a failure.
    pub(super) fn stage_cargo(
        &self,
        session: SessionId,
        player: OnlineId,
        request: VehicleTransfer,
        next: &mut Inventory,
        millis: i64,
        replies: &mut Vec<Body>,
    ) -> Result<(Body, Change), Error> {
        self.check_reservations(session, request.item, request.square, None, None)?;
        if self
            .pending
            .values()
            .any(|p| matches!(&p.transfer, Some(Transfer::Cargo(_))))
        {
            return Err(Error::Field);
        }
        let slot = index(request.part).ok_or(Error::Index)?;
        let mut contents = self.cargo.get(slot).ok_or(Error::Index)?.clone();
        let root = Container::Inventory(Actor::Online(player));
        let item = request.item;
        let (moved, delta) = if request.deposit {
            let moved = next.take(item)?;
            if self.cargo.iter().flatten().any(|v| v.id() == item)
                || self
                    .cargo
                    .iter()
                    .flatten()
                    .chain(std::iter::once(&moved))
                    .map(|v| v.record().len() + 8)
                    .sum::<usize>()
                    > MAX_CARGO_BYTES
            {
                return Err(Error::Length);
            }
            contents.push(moved.clone());
            if !fits(request.part, &contents) {
                return Err(Error::Length);
            }
            let delta = Body::from(request.addition(moved.item()).map_err(|_| Error::Field)?);
            replies.push(encode(Packet::Remove { target: root, item })?);
            replies.push(delta.clone());
            (moved, delta)
        } else {
            let source = contents
                .iter()
                .position(|v| v.id() == item)
                .ok_or(Error::Index)?;
            let moved = contents.remove(source);
            next.insert(moved.clone())?;
            let delta = Body::from(request.removal()?);
            replies.push(delta.clone());
            replies.push(encode(Packet::Add {
                target: root,
                groups: vec![Group {
                    item: moved.item(),
                    second: None,
                }],
            })?);
            (moved, delta)
        };
        replies.push(request.reply(player, Phase::Done(millis))?.into());
        let change = Change {
            request,
            moved,
            definitions: self.definitions.clone().ok_or(Error::Field)?,
            contents,
            delta,
        };
        Ok((
            request.reply(player, Phase::Accepted(millis))?.into(),
            change,
        ))
    }
}

/// Restores or publishes complete compartment changes on the tick.
impl Hub {
    /// Installs the validated `contents` of the registered vehicle on startup.
    ///
    /// # Errors
    ///
    /// Rejects an over-capacity slot before installing any cargo.
    pub(in crate::udp) fn restore_cargo(
        &mut self,
        contents: [Vec<Clothing>; 6],
    ) -> Result<(), Error> {
        if !(1_i16..=6)
            .zip(&contents)
            .all(|(part, items)| fits(part, items))
        {
            return Err(Error::Length);
        }
        self.items.cargo = contents;
        Ok(())
    }

    /// Publishes committed `change` to the introduced viewers other than `session`.
    ///
    /// The actor's private channel carries the identical delta in transaction order.
    /// An overloaded peer needs a new full car before accepting further changes.
    pub(super) fn publish_cargo(&mut self, session: SessionId, change: &Change) {
        let Some(slot) = index(change.request.part).and_then(|i| self.items.cargo.get_mut(i))
        else {
            tracing::error!(
                part = change.request.part,
                "committed vehicle item has no installed container"
            );
            return;
        };
        slot.clone_from(&change.contents);
        let Some(car) = &self.sedan else { return };
        for (&key, viewer) in &mut self.members {
            if key != session
                && viewer.car_known
                && viewer.changes.is_some()
                && self.index.contains_point(key, car.position())
                && !viewer.mailbox.inventory(change.delta.clone(), 1)
            {
                viewer.car_known = false;
            }
        }
    }
}
