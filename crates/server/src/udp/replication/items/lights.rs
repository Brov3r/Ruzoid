//! Held flashlight activation and server-owned ten-minute battery intervals.

use super::*;
use protocol::reference::{
    self, Direction,
    Value::{Bool, I16, I32},
};

/// One full held flashlight projection for `owner` and nearby viewers.
///
/// The immutable `item` and its checked `state` come from the inventory.
///
/// # Errors
///
/// Rejects invalid OnlineIDs, item references and use counts.
fn report(owner: OnlineId, item: ItemId, state: (bool, i32)) -> Result<Body, Error> {
    reference::encode(
        143,
        Direction::Server,
        &[I16(owner.0), I32(item.0), Bool(state.0), I32(state.1)],
    )
    .map(Body::from)
    .map_err(|_| Error::Field)
}

/// Returns the committed `body` privately to an owner after refusal.
///
/// # Errors
///
/// Retires `actor` for a fresh inventory on reconnection if delivery fails.
fn correct(actor: &mut Presence, body: Body) -> Result<(), Error> {
    if actor.mailbox.inventory(body, 1) {
        return Ok(());
    }
    actor.changes = None;
    Err(Error::Length)
}

/// Controls the two reviewed drainable scripts at the inventory owner.
impl Hub {
    /// Reconciles a held light's ID 136 `body` with `session`'s committed root.
    ///
    /// Only the owner can receive a correction. The scheduled charge decision
    /// remains independent of reports, retransmissions and recoveries.
    ///
    /// # Errors
    ///
    /// Rejects stale sessions, pending changes, invalid reports or failed
    /// private delivery. A failed delivery retires the stale projection.
    pub(in crate::udp::replication) fn light_stats(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        if actor.changes.is_none() || self.items.has_pending(session) || self.windows.timed(session)
        {
            return Err(Error::Index);
        }
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        if let Some((id, active, uses)) = inventory.reconcile_light_stats(body)? {
            let correction = report(actor.id, id, (active, uses))?;
            correct(actor, correction)?;
        }
        Ok(())
    }

    /// Validates a direct ID 143 `body` for authenticated `session`.
    ///
    /// # Errors
    ///
    /// Rejects foreign slots, malformed reports and unsupported changes.
    pub(in crate::udp::replication) fn activate_item(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let ([0x86, 0, 143, ..], [I16(0), I32(id), Bool(active), I32(uses)]) =
            (body, fields.as_slice())
        else {
            return Err(Error::Message);
        };
        self.stage_light(session, ItemId(*id), Some((*active, *uses)))
    }

    /// Stages a power `switch` or one battery interval for `session`'s held `item`.
    ///
    /// A reported charge can only corroborate the committed count. Equal
    /// power states are observations and do not repeat decisions.
    ///
    /// # Errors
    ///
    /// Rejects stale sessions, absent hands, conflicting operations,
    /// invalid character snapshots and failed corrections.
    fn stage_light(
        &mut self,
        session: SessionId,
        item: ItemId,
        switch: Option<(bool, i32)>,
    ) -> Result<(), Error> {
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        if self.items.has_pending(session) || self.windows.timed(session) || actor.changes.is_none()
        {
            return Err(Error::Index);
        }
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        if !inventory.held(item) {
            return Err(Error::Field);
        }
        let current = inventory
            .get(item)
            .and_then(Clothing::flashlight)
            .ok_or(Error::Field)?;
        let correction = report(actor.id, item, current)?;
        let action = if let Some((active, count)) = switch {
            if count != current.1 || (active && count == 0) {
                return correct(actor, correction);
            }
            if current.0 == active {
                return Ok(());
            }
            Action::ActivateItem { item, active }
        } else {
            if !current.0 {
                return Ok(());
            }
            Action::UseCharge { item }
        };
        let mut next = inventory.clone();
        let definitions = self.items.definitions.as_deref().ok_or(Error::Index)?;
        let state = next.update_light(item, switch.map(|s| s.0), definitions)?;
        let report = report(actor.id, item, state)?;
        let hands = next.sync_public_hands(actor.id)?.into();
        let event = Event { session, action };
        if !self.events.permits(event, Edit::None) {
            return correct(actor, correction);
        }
        self.items.pending.insert(
            session,
            Pending {
                event,
                reference: None,
                deadline: Instant::now(),
                next,
                appearance: None,
                clothing: None,
                visuals: None,
                hands: None,
                transaction: false,
                replies: Replies::Light {
                    report,
                    correction,
                    hands,
                },
                transfer: None,
                placements: Vec::new(),
                result: None,
            },
        );
        Ok(())
    }

    /// Schedules active light charges at ten-minute boundaries of game time.
    ///
    /// `elapsed` uses the world's active real-time clock at sixteen game
    /// seconds per second. Inspect at most two hands per player per boundary
    /// and retry busy owners from a bounded queue. No transaction is created
    /// twice for a two-handed instance or a repeated tick.
    pub(super) fn charge_lights(&mut self, elapsed: Duration) {
        let interval = elapsed.as_millis() / 37_500;
        if interval > self.items.light_interval {
            self.items.light_interval = interval;
            self.items.due_lights.clear();
            for (&session, actor) in &self.members {
                let Some((_, inventory)) = &actor.inventory else {
                    continue;
                };
                let [first, second] = inventory.hand_ids();
                for id in [first, second.filter(|id| Some(*id) != first)]
                    .into_iter()
                    .flatten()
                {
                    if matches!(
                        inventory.get(id).and_then(Clothing::flashlight),
                        Some((true, _))
                    ) {
                        self.items.due_lights.push_back((session, id));
                    }
                }
            }
        }
        for _ in 0..self.items.due_lights.len().min(32) {
            let Some((session, item)) = self.items.due_lights.pop_front() else {
                break;
            };
            if !self.members.contains_key(&session) {
                continue;
            }
            if self.items.has_pending(session) || self.windows.timed(session) {
                self.items.due_lights.push_back((session, item));
                continue;
            }
            if let Err(error) = self.stage_light(session, item, None) {
                tracing::debug!(client_id = session.0, item_id = item.0, %error, "flashlight interval no longer applicable");
            }
        }
    }
}
