//! Private rejections for unsupported construction and fishing starts.

use super::{Body, Error, Hub, SessionId};
use crate::udp::replication::items::fresh;
use protocol::{
    equipment::ActionId,
    reference::{Direction, validate},
};

/// Resolves unsupported activities before gameplay or inventory dispatch.
impl Hub {
    /// Validates `body` from the primary player of the admitted generation `from`.
    ///
    /// The client correlates the rejection with its timed reference, independently
    /// of the packet kind. Only a queued refusal advances that shared counter.
    /// Saturation closes the session just like a failed timed inventory refusal.
    ///
    /// # Errors
    ///
    /// Rejects malformed, stale, overlapping or unsupported requests, rate
    /// exhaustion and delivery failure. No game script or item data is applied.
    pub(super) fn decline_activity(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let [
            0x86,
            0,
            packet @ (123 | 124),
            reference,
            1,
            0,
            0,
            payload @ ..,
        ] = body
        else {
            return Err(Error::Message);
        };
        let actor = self.members.get_mut(&from).ok_or(Error::Index)?;
        let action = ActionId(*reference);
        if actor.inventory.is_none()
            || actor.changes.is_none()
            || self.items.has_pending(from)
            || self.windows.timed(from)
            || !fresh(actor, action, false)
        {
            return Err(Error::Field);
        }
        validate(body, Direction::Client).map_err(|_| Error::Field)?;
        let suffix = match (packet, payload) {
            (123, _) => &[][..],
            // Only a start retains the mask, rod and three finite coordinates.
            (124, [1, ..]) => payload,
            _ => return Err(Error::Field),
        };
        if !actor.mailbox.admit_refusal() {
            return Err(Error::Length);
        }
        let mut reply = Vec::with_capacity(7 + suffix.len());
        reply.extend([0x86, 0, *packet, *reference, 0]);
        reply.extend(actor.id.0.to_be_bytes());
        reply.extend_from_slice(suffix);
        validate(&reply, Direction::Server).map_err(|_| Error::Field)?;
        if !actor.mailbox.inventory(Body::from(reply), 1) {
            actor.changes = None;
            tracing::debug!(
                client_id = from.0,
                packet_id = *packet,
                "activity refusal queue unavailable"
            );
            return Err(Error::Length);
        }
        actor.completed[0] = Some(action);
        Ok(())
    }
}
