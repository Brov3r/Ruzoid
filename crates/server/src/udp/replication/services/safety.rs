//! Monotonic, server-owned safety transitions without combat or administrative effects.

use super::{Action, Error, Event, Hub, Instant, Mode, Notice, SessionId};
use protocol::{connected::Safety, cooperative::Packet};
use std::time::Duration;

/// Default SafetyToggleTimer in this client's real-time clock.
const DELAY: Duration = Duration::from_secs(2);

/// Current target and deadline, sampled lazily on the tick or at delivery.
///
/// The supported game actions cannot initiate a PvP hit cooldown.
#[derive(Clone, Copy)]
pub(in crate::udp::replication) struct Protection {
    /// Protection immediately before this transition.
    previous: bool,
    /// Final protection after the deadline.
    target: bool,
    /// Absent on initial admission or restoration from an earlier connection.
    until: Option<Instant>,
}

/// Computes remaining time without advancing shared state on a network thread.
impl Protection {
    /// Restores the `enabled` flag while resetting both timers and the previous flag.
    pub(in crate::udp::replication) fn restored(enabled: bool) -> Self {
        Self {
            previous: true,
            target: enabled,
            until: None,
        }
    }

    /// Projects current safety at monotonic `now` for introduction or ID 23.
    pub(in crate::udp::replication) fn current(self, now: Instant) -> Safety {
        let remaining = self.until.map_or(Duration::ZERO, |deadline| {
            deadline.saturating_duration_since(now)
        });
        Safety {
            enabled: self.target && remaining.is_zero(),
            previous: self.previous,
            toggle: remaining.as_secs_f32(),
            cooldown: 0.0,
        }
    }
}

/// Authenticates each safety press before starting the timer and announcing it.
impl Hub {
    /// Attempts the transition requested by `from` in `body` at monotonic `now`.
    ///
    /// Both flags must describe the state before the press. Reports during
    /// a pending toggle or with different flags are stale, not new decisions.
    ///
    /// # Errors
    ///
    /// Rejects malformed reports, unknown generations or an unavailable owner
    /// queue. No observer sees a transition if the owner cannot be notified.
    pub(super) fn toggle_safety(
        &mut self,
        from: SessionId,
        body: &[u8],
        now: Instant,
    ) -> Result<(), Error> {
        let Packet::Safety {
            player: None,
            enabled,
            previous,
            cooldown,
            toggle,
        } = Packet::decode_client(body).map_err(|_| Error::Field)?
        else {
            return Err(Error::Message);
        };
        let actor = self.members.get_mut(&from).ok_or(Error::Index)?;
        let current = actor.safety.borrow().current(now);
        if current.toggle != 0.0
            || current.cooldown != 0.0
            || cooldown != 0.0
            || toggle != 0.0
            || current.enabled != enabled
            || current.previous != previous
        {
            return Ok(());
        }
        let next = Protection {
            previous: current.enabled,
            target: !current.enabled,
            until: Some(now + DELAY),
        };
        let report = next.current(now).notification(actor.id)?;
        let event = Event {
            session: from,
            action: Action::Safety {
                enabled: next.target,
            },
        };
        self.events.run(event, || {
            let permit = actor.mailbox.tx.try_reserve().map_err(|_| Error::Length)?;
            actor.intro = None;
            actor.safety.send_replace(next);
            permit.send(Notice {
                body: report.into(),
                mode: Mode::Reliable,
                subject: None,
            });
            Ok(())
        })
    }
}
