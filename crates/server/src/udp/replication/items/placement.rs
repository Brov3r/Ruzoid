//! In-place supply positioning against committed, introduced world items.

use super::*;
use protocol::reference::{
    self, Direction,
    Value::{F32, I8, I32},
};

/// One versioned ground row and its replacement at the same insertion index.
pub(super) struct Change {
    /// Expected record and insertion for the SQLite comparison.
    pub(super) before: Arc<FloorDrop>,
    /// Insertion for new viewers after commitment.
    pub(super) after: Arc<FloorDrop>,
    /// Full item for subsequent pickups and adjustment.
    pub(super) item: Clothing,
    /// XYZ fractions of the original tile, in the unit interval.
    pub(super) offsets: [f32; 3],
    /// Server-generated notification for other relevant viewers.
    pub(super) report: Body,
}

/// Projects the committed or proposed `item` on `square` at the supplied `offsets`.
///
/// # Errors
///
/// Rejects missing angles, invalid IDs and unrepresentable offsets.
fn message(item: &Clothing, square: Square, offsets: [f32; 3]) -> Result<Body, Error> {
    let [x, y, z] = offsets;
    let [rx, ry, rz] = item.rotation().ok_or(Error::Field)?;
    reference::encode(
        142,
        Direction::Server,
        &[
            I32(square.x),
            I32(square.y),
            I8(square.z),
            I32(item.id().0),
            F32(x),
            F32(y),
            F32(z),
            F32(rx),
            F32(ry),
            F32(rz),
        ],
    )
    .map(Body::from)
    .map_err(|_| Error::Field)
}

/// Reserves an existing floor item using the inventory transaction queue.
impl Hub {
    /// Admits a verified ID 142 `body` from the current `session`.
    ///
    /// The square and instance are immutable. Repeated settings bypass
    /// policy and persistence. A veto can restore only explicit prior angles.
    ///
    /// # Errors
    ///
    /// Rejects foreign or stale sessions, unsupported placement types,
    /// unseen or inaccessible squares, conflicting claims and invalid values.
    pub(in crate::udp::replication) fn adjust_placement(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        if self.items.has_pending(session) || self.windows.timed(session) || actor.changes.is_none()
        {
            return Err(Error::Field);
        }
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let definitions = self.items.definitions.as_deref().ok_or(Error::Index)?;
        let input = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let (
            [0x86, 0, 142, ..],
            [
                I32(x),
                I32(y),
                I8(z),
                I32(id),
                F32(dx),
                F32(dy),
                F32(dz),
                F32(rx),
                F32(ry),
                F32(rz),
            ],
        ) = (body, input.as_slice())
        else {
            return Err(Error::Message);
        };
        let square = Square {
            x: *x,
            y: *y,
            z: *z,
        };
        let item = ItemId(*id);
        if !actor.known_items.contains(&item)
            || !in_floor_window(actor, square)
            || !reachable(&self.windows, actor.position, square)
        {
            return Err(Error::Index);
        }
        self.items
            .check_reservations(session, item, square, None, None)?;
        let source = self
            .items
            .square(square)
            .find(|entry| entry.row.item == item)
            .ok_or(Error::Index)?;
        let old_offsets = source.row.offsets()?;
        let offsets = [*dx, *dy, *dz];
        let angles = [*rx, *ry, *rz];
        if source.garment.rotation() == Some(angles) && old_offsets == offsets {
            return Ok(());
        }
        let rotated = source.garment.with_rotation(angles, definitions)?;
        let after = Arc::new(source.row.repositioned(&rotated, offsets)?);
        let report = message(&rotated, square, offsets)?;
        let correction = source
            .garment
            .rotation()
            .map(|_| message(&source.garment, square, old_offsets))
            .transpose()?;
        let event = Event {
            session,
            action: Action::PlaceItem { item, square },
        };
        if !self.events.permits(event, Edit::None) {
            if let Some(prior) = correction {
                actor.mailbox.private_reply(prior)?;
            }
            return Ok(());
        }
        let change = Change {
            before: source.row.clone(),
            after,
            item: rotated,
            offsets,
            report,
        };
        self.items.pending.insert(
            session,
            Pending {
                event,
                reference: None,
                deadline: Instant::now(),
                next: inventory.clone(),
                appearance: None,
                clothing: None,
                visuals: None,
                hands: None,
                transaction: false,
                replies: Replies::Placement(correction),
                transfer: Some(Transfer::Placement(Arc::new(change))),
                placements: Vec::new(),
                result: None,
            },
        );
        Ok(())
    }
}
