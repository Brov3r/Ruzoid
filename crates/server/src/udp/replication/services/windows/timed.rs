//! Context-menu impacts share the existing window reservation and character FIFO.

use super::*;
use crate::udp::replication::items::fresh;

/// Unadjusted 35 action units at 20 ms per unit.
const DURATION: Duration = Duration::from_millis(700);

/// Paired character snapshots shared by the pending action and storage worker.
#[derive(Clone)]
pub(super) struct Impact {
    /// Authoritative character before the exposed-hand impact.
    pub(super) before: Inventory,
    /// Proposed injury with the original inventory contents.
    pub(super) after: Inventory,
}

/// Completion state that cannot be reconstructed from a direct pane report.
pub(super) struct Timed {
    /// Fixed reference consumed at authorization.
    reference: ActionId,
    /// Earliest instant at which the write may enter the worker.
    pub(super) deadline: Instant,
    /// Character state to install only on successful commit.
    pub(super) impact: Arc<Impact>,
    /// Private damage projection on channel ten.
    damage: Body,
    /// Private completion on the shared timed-action channel.
    done: Body,
}

/// Staging and publication of the private character half of an impact.
impl Timed {
    /// Requires that `actor` still holds the exact items authorized at admission.
    pub(super) fn hands_match(&self, actor: &Presence) -> bool {
        actor.inventory.as_ref().is_some_and(|(_, inventory)| {
            inventory.hand_ids() == self.impact.before.hand_ids() && inventory.exposed_hands()
        })
    }

    /// Stages an injury and both replies for `actor` and `reference`.
    ///
    /// # Errors
    ///
    /// Rejects missing or unsupported character state and invalid replies.
    fn stage(actor: &Presence, reference: ActionId) -> Result<(Self, Body), Error> {
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let (after, damage) = crate::udp::join::wound::window(inventory, actor.id)?;
        let message = |duration| {
            Packet::TimedResult {
                action: reference,
                player: actor.id,
                duration,
            }
            .encode()
            .map(Body::from)
            .map_err(|_| Error::Field)
        };
        let accept = message(Some(
            i64::try_from(DURATION.as_millis()).map_err(|_| Error::Length)?,
        ))?;
        let done = message(None)?;
        Ok((
            Self {
                reference,
                deadline: Instant::now() + DURATION,
                impact: Arc::new(Impact {
                    before: inventory.clone(),
                    after,
                }),
                damage: damage.into(),
                done,
            },
            accept,
        ))
    }

    /// Completes the private exchange for `actor` according to the `committed` result.
    ///
    /// A broken connection reloads from disk. A failure never sends Done.
    pub(super) fn complete(self, actor: &mut Presence, committed: bool) {
        let delivered = if committed {
            if let Some((_, inventory)) = &mut actor.inventory {
                *inventory = Arc::unwrap_or_clone(self.impact).after;
                actor.intro = None;
                actor.mailbox.tx.capacity() >= 2
                    && actor.mailbox.inventory(self.damage, 10)
                    && actor.mailbox.inventory(self.done, 1)
            } else {
                false
            }
        } else {
            Hub::refuse(actor, self.reference, false).is_ok()
        };
        if !delivered {
            tracing::debug!(
                online_id = actor.id.0,
                committed,
                "closing session to reload window outcome"
            );
            actor.changes = None;
        }
    }
}

/// Session-scoped conflict checks for the inventory owner.
impl Changes {
    /// Returns whether `session` has a reserved timed impact, pane or curtain action.
    pub(in crate::udp::replication) fn timed(&self, session: SessionId) -> bool {
        self.openings.busy(session)
            || self
                .pending
                .iter()
                .any(|p| p.event.session == session && p.timed.is_some())
    }
}

/// Single-owner arbitration of timed building impacts.
impl Hub {
    /// Cancels an unsubmitted window action for `session` with the exact `reference`.
    pub(in crate::udp::replication) fn cancel_window(
        &mut self,
        session: SessionId,
        reference: ActionId,
    ) {
        self.windows
            .openings
            .cancel(session, Some(reference), &self.events);
        if let Some(index) = self.windows.pending.iter().position(|p| {
            p.event.session == session
                && p.result.is_none()
                && p.timed.as_ref().is_some_and(|t| t.reference == reference)
        }) {
            let removed = self.windows.pending.swap_remove(index);
            self.events.emit(Outcome::Cancelled(removed.event));
        }
    }

    /// Reserves one eligible building pane for a fresh request `body` from `session`.
    ///
    /// The caller excludes overlapping item operations. The active reference
    /// stays consumed on cancellation, departure or storage failure.
    ///
    /// # Errors
    ///
    /// Rejects foreign or stale requests, unencodable replies or saturated delivery.
    pub(in crate::udp::replication) fn timed_window(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        let (reference, window) = smash_window(body, actor.id).map_err(|_| Error::Field)?;
        if !fresh(actor, reference, false) {
            return Err(Error::Field);
        }
        actor.completed[0] = Some(reference);
        let decline = |reason: &'static str| {
            tracing::debug!(
                client_id = session.0,
                reference = reference.0,
                ?window,
                reason,
                "declined window strike"
            );
            Self::refuse(actor, reference, false)
        };
        let state = &mut self.windows;
        let Some((pair, player)) = [false, true].into_iter().find_map(|reverse| {
            let pair = Pair::directed(window, reverse)?.surveyed(&self.items)?;
            Some((pair, pair.player(actor)?))
        }) else {
            return decline("unknown pane or actor outside both sides");
        };
        if !actor
            .inventory
            .as_ref()
            .is_some_and(|(_, owned)| owned.exposed_hands())
        {
            return decline("unsupported held item");
        }
        if state.edits.boarded(window) || self.items.building_at(window.square) {
            return decline("barricaded or reserved opening");
        }
        let Ok(control) = state.openings.strike(window, session) else {
            return decline("open or reserved pane");
        };
        if state.broken.contains(&(window.square, window.index)) {
            return decline("already broken");
        }
        if state.pending.len() >= 128
            || state
                .pending
                .iter()
                .any(|p| p.event.session == session || p.pair.window.square == window.square)
        {
            return decline("pending impact");
        }
        let messages = pair.messages()?;
        let (timed, accept) = match Timed::stage(actor, reference) {
            Ok(staged) => staged,
            Err(error) => {
                tracing::debug!(client_id = session.0, ?error, "unsupported window impact");
                return decline("unavailable injury");
            }
        };
        let event = Event {
            session,
            action: Action::SmashWindow {
                reference: Some(reference),
                window,
                glass: pair.glass(),
            },
        };
        state.reports.remove(&session);
        if !self.events.permits(event, Edit::None) {
            return decline("cancelled by policy");
        }
        if !actor.mailbox.inventory(accept, 1) {
            self.events.emit(Outcome::Rejected(event));
            return Err(Error::Length);
        }
        state.pending.push(Pending {
            control,
            timed: Some(timed),
            event,
            player,
            pair,
            messages,
            result: None,
        });
        self.events.emit(Outcome::Started(event, DURATION));
        Ok(())
    }
}
