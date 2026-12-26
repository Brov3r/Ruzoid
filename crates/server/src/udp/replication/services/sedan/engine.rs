//! Manual ignition for the installed hotwired vehicle and its monotonic clock.

use super::*;
use crate::udp::replication::items::fresh;
use protocol::vehicles::{ignition, updates::Engine};
use std::time::Duration;

/// Projects successful ignition and manual shutdown using separate engine blocks.
impl Sedan {
    /// Encodes the effective engine features for a proposed `state`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent identifiers, placement or mechanical parameters.
    fn engine_body(&self, state: EngineState) -> Result<Body, Error> {
        let mut update = self.update();
        update.engine = Some(Engine {
            state,
            quality: car::ENGINE_QUALITY,
            loudness: car::ENGINE_LOUDNESS,
            power: car::ENGINE_POWER,
        });
        update.encode().map(Into::into)
    }

    /// Returns the next supported transition when its time has passed at `now`.
    fn due(&self, now: Instant) -> Option<EngineState> {
        let elapsed = now.saturating_duration_since(self.since);
        match self.engine {
            EngineState::Starting if !elapsed.is_zero() => Some(EngineState::StartingSuccess),
            EngineState::StartingSuccess if elapsed > Duration::from_millis(1500) => {
                Some(EngineState::Running)
            }
            EngineState::TurnedOff if elapsed > Duration::from_secs(2) => Some(EngineState::Idle),
            _ => None,
        }
    }
}

/// Matches actions without vehicle fields to the driver's authenticated seat.
impl Hub {
    /// Applies `request` from `session` only to its installed, healthy vehicle.
    ///
    /// An absent request denotes the verified argument-free keyboard command.
    ///
    /// # Errors
    ///
    /// Rejects stale requests, non-drivers, exhausted batteries, incompatible
    /// states or unavailable reply capacity before changing ignition state.
    pub(in crate::udp::replication) fn ignition(
        &mut self,
        session: SessionId,
        request: Option<ignition::Request>,
    ) -> Result<(), Error> {
        let id = self.sedan.as_ref().ok_or(Error::Index)?.id();
        let (car, actor, rider) = self.car_actor(session, id)?;
        let reference = request.map(|r| r.action);
        if car.driver() != Some((session, rider.player, actor.id))
            || request.is_some_and(|r| r.actor != actor.id || !fresh(actor, r.action, false))
            || actor.mailbox.tx.capacity() < if request.is_some() { 3 } else { 1 }
            || self.items.has_pending(session)
            || self.windows.timed(session)
        {
            return Err(Error::Field);
        }
        let start = request.is_none_or(|r| r.operation == ignition::Operation::Start);
        let model = car.saved.model();
        let (state, charge) = match (start, car.engine) {
            (true, EngineState::Idle)
                if model.hotwired && model.fuel > 0.0 && car.saved.charge - 0.025 >= 0.1 =>
            {
                (EngineState::Starting, car.saved.charge - 0.025)
            }
            (false, EngineState::Running) if model.fuel > 0.0 => {
                (EngineState::TurnedOff, car.saved.charge)
            }
            _ => return Err(Error::Field),
        };
        let report = car.engine_body(state)?;
        let shutdown = car
            .heater
            .filter(|h| !start && h.active)
            .map(|mut heater| {
                heater.active = false;
                car.update()
                    .encode_heater(heater)
                    .map(|bytes| (heater, Body::from(bytes)))
            })
            .transpose()?;
        let receipts = reference
            .map(|action| {
                let timed = |duration| {
                    Packet::TimedResult {
                        action,
                        player: actor.id,
                        duration,
                    }
                    .encode()
                    .map(Body::from)
                    .map_err(|_| Error::Field)
                };
                Ok::<_, Error>((timed(Some(0))?, timed(None)?))
            })
            .transpose()?;
        let event = Event {
            session,
            action: Action::CarEngine {
                vehicle: id,
                reference,
                start,
            },
        };
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        let car = self.sedan.as_mut().ok_or(Error::Index)?;
        let allowed = self.events.permits(event, Edit::None);
        if let Some(action) = reference {
            actor.completed[0] = Some(action);
            if !allowed {
                return Self::refuse(actor, action, false);
            }
        } else if !allowed {
            return Ok(());
        }
        car.saved.charge = charge;
        car.dirty |= start;
        car.engine = state;
        car.since = Instant::now();
        if let Some((accept, done)) = receipts
            && (!actor.mailbox.inventory(accept, 1) || !actor.mailbox.inventory(done, 1))
        {
            actor.changes = None;
            tracing::debug!(
                client_id = session.0,
                "engine action receipts not delivered"
            );
        }
        if let Some((heater, body)) = shutdown {
            car.heater = Some(heater);
            self.car_control(body, None);
        }
        self.car_control(report, None);
        self.events.emit(Outcome::Applied(event));
        Ok(())
    }

    /// Advances one due phase at `now` and resolves authority against the current seat.
    pub(super) fn advance_engine(&mut self, now: Instant) {
        let Some(car) = &mut self.sedan else {
            return;
        };
        let Some(state) = car.due(now) else {
            return;
        };
        let driver = car
            .driver()
            .filter(|_| state == EngineState::Running && !car.controlled);
        let authority = driver
            .map(|(_, _, online)| {
                let mut update = car.update();
                update.authority = Some(Authority::Driver(online));
                update.encode().map(Body::from)
            })
            .transpose();
        let (Ok(report), Ok(grant)) = (car.engine_body(state), authority) else {
            tracing::error!(vehicle_id = car.id().0, ?state, "invalid engine projection");
            car.engine = EngineState::Idle;
            car.controlled = false;
            return;
        };
        car.engine = state;
        car.since = now;
        if grant.is_some() {
            car.controlled = true;
            car.saved.pose = car.saved.pose.grant(car.now_ms());
        }
        self.car_control(report, None);
        if let Some(grant) = grant {
            self.car_control(grant, None);
        }
    }
}
