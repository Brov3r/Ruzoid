//! Self-treatment uses the same exclusive character reservation as crafting.

use super::*;
use crate::udp::join::bandage;
use protocol::equipment::Dressing;

/// Admission and motion interruption at the tick owner.
impl Hub {
    /// Authorizes the private treatment `body` for the active `session`.
    ///
    /// The caller already excluded simultaneous inventory and pane changes.
    ///
    /// # Errors
    ///
    /// Rejects a malformed request, a stale generation or reference, or failed delivery.
    pub(super) fn bandage(&mut self, session: SessionId, body: &[u8]) -> Result<(), Error> {
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        let request = Dressing::decode(body, actor.id).map_err(|_| Error::Field)?;
        let reference = match request {
            Dressing::Apply(owned) => owned.action,
            Dressing::Remove { action, .. } => action,
        };
        if !fresh(actor, reference, false) {
            return Err(Error::Field);
        }
        let (duration, change) = match self
            .items
            .stage_dressing(session, actor, request, reference)
        {
            Ok(candidate) => candidate,
            Err(error) => {
                actor.completed[0] = Some(reference);
                tracing::debug!(client_id = session.0, ?error, "declined self-treatment");
                return Self::refuse(actor, reference, false);
            }
        };
        self.approve_timed(session, reference, duration, Ok(change))
    }

    /// Rejects an unsubmitted leg dressing when `session` moves, or any dressing while `running`.
    ///
    /// Only a disconnect can make a submitted result private to the next login.
    pub(in crate::udp::replication) fn interrupt_bandage(
        &mut self,
        session: SessionId,
        running: bool,
    ) {
        if self.items.pending.get(&session).is_some_and(|p| {
            p.result.is_none()
                && matches!(
                    p.event.action,
                    Action::Bandage { part, .. } | Action::RemoveBandage { part, .. }
                        if running || part > 10
                )
        }) && let Some(pending) = self.items.pending.remove(&session)
        {
            self.finish_item(session, pending, Some(false));
        }
    }
}

/// Resolves clean rags from the same world definitions as the inventory worker.
impl Store {
    /// Builds the private admission and commit messages for `actor` in `session`.
    ///
    /// Returns the treatment duration and a candidate bound to `request` and its `reference`.
    ///
    /// # Errors
    ///
    /// Rejects a running actor, missing inventory, an unsupported treatment,
    /// or a failure to encode the resulting appearance or owner messages.
    fn stage_dressing(
        &self,
        session: SessionId,
        actor: &Presence,
        request: Dressing,
        reference: ActionId,
    ) -> Result<(Duration, (Body, Pending)), Error> {
        if actor.running {
            return Err(Error::Field);
        }
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Field)?;
        let (treatment, action) = match request {
            Dressing::Apply(owned) => (
                bandage::prepare(inventory, actor.id, owned)?,
                Action::Bandage {
                    reference,
                    item: owned.item,
                    part: owned.part,
                },
            ),
            Dressing::Remove { part, .. } => {
                let definitions = self.definitions.as_deref().ok_or(Error::Field)?;
                let item = instance()?;
                let rag = Clothing::loot(item, "RippedSheets", definitions)?;
                (
                    bandage::remove(inventory, actor.id, part, rag)?,
                    Action::RemoveBandage {
                        reference,
                        item,
                        part,
                    },
                )
            }
        };
        let appearance = treatment.after.appearance()?;
        let message = |duration| {
            encode(Packet::TimedResult {
                action: reference,
                player: actor.id,
                duration,
            })
        };
        let duration = treatment.duration;
        let accept = message(Some(
            i64::try_from(duration.as_millis()).map_err(|_| Error::Length)?,
        ))?;
        let mut replies = Vec::with_capacity(treatment.messages.len() + 1);
        replies.extend(
            treatment
                .messages
                .into_iter()
                .map(|(channel, body)| (channel, Body::from(body))),
        );
        replies.push((1, message(None)?));
        let event = Event { session, action };
        let pending = Pending {
            event,
            reference: Some(reference),
            deadline: Instant::now() + duration,
            next: treatment.after,
            appearance: Some(appearance),
            clothing: None,
            visuals: None,
            hands: None,
            transaction: false,
            replies: match treatment.delta {
                Some(delta) => Replies::Supplement {
                    delta: delta.into(),
                    ordered: replies,
                },
                None => Replies::Treatment(replies),
            },
            transfer: None,
            placements: Vec::new(),
            result: None,
        };
        Ok((duration, (accept, pending)))
    }
}
