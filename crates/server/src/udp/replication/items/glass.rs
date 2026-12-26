//! One authenticated on-foot report per entry onto committed loose glass.

use super::*;
use crate::udp::replication::windows::Changes;
use protocol::reference::{self, Direction, Value};

/// Returns the exact tile of a live, barefoot `actor` on glass from `windows`.
///
/// Callers exclude seated passengers. Published profiles exclude god mode.
pub(super) fn contact(actor: &Presence, windows: &Changes) -> Option<Square> {
    let [x, y, z] = actor.position.map(f32::floor);
    if !(-32.0..=31.0).contains(&z)
        || !(0.0..65536.0).contains(&x)
        || !(0.0..65536.0).contains(&y)
        || actor.changes.as_ref().is_none_or(|tx| tx.is_closed())
    {
        return None;
    }
    // Floored values are exact integers within the checked map ranges.
    let square = Square {
        x: x as i32,
        y: y as i32,
        z: z as i8,
    };
    // Keep ordinary motion independent of the number of carried items.
    (windows.has_glass(square) && actor.inventory.as_ref()?.1.exposed_feet()).then_some(square)
}

/// Couples an accepted movement to the exclusive character transaction queue.
impl Hub {
    /// Retires any previous contact when `session` crosses a tile boundary.
    ///
    /// A queued but unsubmitted injury cannot follow the player to the next
    /// tile. A submitted write belongs to the already confirmed prior step.
    pub(in crate::udp::replication) fn glass_transition(&mut self, session: SessionId) {
        if self.items.pending.get(&session).is_some_and(|pending| {
            pending.result.is_none() && matches!(pending.event.action, Action::StepOnGlass { .. })
        }) && let Some(pending) = self.items.pending.remove(&session)
        {
            self.events.emit(Notice::Cancelled(pending.event));
        }
        let seated = self.riding(session);
        let Some(actor) = self.members.get_mut(&session) else {
            return;
        };
        actor.glass_step = if seated
            || self.windows.is_empty()
            || self.items.has_pending(session)
            || self.windows.timed(session)
        {
            None
        } else {
            contact(actor, &self.windows)
        };
    }

    /// Consumes the single entry for `session` on a verified primary slot `body`.
    ///
    /// A report can never arm a later movement. No wound or message becomes
    /// visible until the character transaction succeeds.
    ///
    /// # Errors
    ///
    /// Rejects malformed or foreign reports, stale sessions and invalid
    /// survivor records. Ineligible contacts have no effect.
    pub(in crate::udp::replication) fn step_on_glass(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        if !body.starts_with(&[0x86, 0, 175])
            || !matches!(
                reference::decode(body, Direction::Client).as_deref(),
                Ok([Value::I16(0)])
            )
        {
            return Err(Error::Message);
        }
        if self.riding(session) {
            return Ok(());
        }
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        let Some(square) = actor.glass_step.take() else {
            return Ok(());
        };
        if self.items.has_pending(session)
            || self.windows.timed(session)
            || contact(actor, &self.windows) != Some(square)
        {
            return Ok(());
        }
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let Some(wound) = crate::udp::join::wound::step(inventory, actor.id)? else {
            return Ok(());
        };
        let event = Event {
            session,
            action: Action::StepOnGlass {
                square,
                part: wound.foot,
            },
        };
        if self.events.permits(event, Edit::None) {
            self.items.pending.insert(
                session,
                Pending {
                    event,
                    reference: None,
                    deadline: Instant::now(),
                    next: wound.after,
                    appearance: None,
                    clothing: None,
                    visuals: None,
                    hands: None,
                    transaction: false,
                    replies: Replies::Treatment(vec![(10, wound.damage.into())]),
                    transfer: None,
                    placements: Vec::new(),
                    result: None,
                },
            );
        }
        Ok(())
    }
}
