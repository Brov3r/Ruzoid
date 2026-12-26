//! Read-only reconciliation of ID 149 against the committed root inventory.

use super::{Body, Error, Hub, SessionId};

/// Validates owner reports at the inventory's tick boundary.
impl Hub {
    /// Returns a private correction for a conflicting `body` from `session`.
    ///
    /// A matching observation returns absence. No event runs because this
    /// path cannot propose edits or change the item, inventory or database.
    ///
    /// # Errors
    ///
    /// Rejects stale sessions, pending writes, unsupported item states,
    /// foreign ownership, absent definitions and invalid field blocks.
    pub(in crate::udp::replication) fn sync_item_fields(
        &self,
        session: SessionId,
        body: &[u8],
    ) -> Result<Option<Body>, Error> {
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        if actor.changes.is_none() || self.items.has_pending(session) || self.windows.timed(session)
        {
            return Err(Error::Index);
        }
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let definitions = self.items.definitions.as_deref().ok_or(Error::Index)?;
        inventory
            .reconcile_plain_fields(actor.id, definitions, body)
            .map(|reply| reply.map(Body::from))
    }
}
