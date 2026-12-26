//! Tick-owned driver switches and prediction corrections on the ordered vehicle channel.

use super::*;
use crate::events::CarSignal;
use protocol::vehicles::{signals, stoplights};

/// Electrical switches that share a single vehicle projection.
#[derive(Clone, Copy, Default)]
pub(super) struct Signals {
    /// Last accepted pedal indication.
    pub(super) brake: bool,
    /// Dashboard light switch, retained when the driver leaves.
    pub(super) headlights: bool,
    /// Active while the current driver holds the horn.
    pub(super) horn: bool,
    /// Coalesce automatic pedal predictions following a refusal until the next edge.
    brake_veto: bool,
}

/// Builds vehicle updates from the proposed values before changing the current car.
impl Sedan {
    /// Encodes the headlight switch, pedal and powered bulbs from `next`.
    ///
    /// # Errors
    ///
    /// Rejects an invalid vehicle identifier or position.
    pub(super) fn light_body(&self, next: Signals) -> Result<Body, Error> {
        self.update()
            .encode_lights_with_power(next.headlights, next.brake, self.saved.charge > 0.0)
            .map(Into::into)
    }

    /// Encodes only the block affected by `signal` in `next`.
    ///
    /// # Errors
    ///
    /// Rejects an invalid vehicle identifier or position.
    fn signal_body(&self, signal: CarSignal, next: Signals) -> Result<Body, Error> {
        match signal {
            CarSignal::Horn => self.update().encode_horn(next.horn).map(Into::into),
            _ => self.light_body(next),
        }
    }
}

/// Validates the implicit vehicle owner before any change or correction.
impl Hub {
    /// Applies an exact switch request in `body` for the driver `session`.
    ///
    /// # Errors
    ///
    /// Rejects invalid commands, a stale seat, unavailable power or reply capacity.
    pub(in crate::udp::replication::services) fn driver_signal(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        if let Some(setting) = protocol::vehicles::heater::command(body) {
            return self.heater_request(session, setting);
        }
        let (signal, on) = if let Some(on) = stoplights::command(body) {
            (CarSignal::Brake, on)
        } else if let Some(on) = signals::headlights(body) {
            (CarSignal::Headlights, on)
        } else if let Some(on) = signals::horn(body) {
            (CarSignal::Horn, on)
        } else {
            return Err(Error::Field);
        };
        let vehicle = self.sedan.as_ref().ok_or(Error::Index)?.id();
        let (car, actor, rider) = self.car_actor(session, vehicle)?;
        if car.driver() != Some((session, rider.player, actor.id))
            || actor.mailbox.tx.capacity() == 0
            || (signal == CarSignal::Horn && on && car.saved.charge <= 0.0)
        {
            return Err(Error::Field);
        }
        let mut next = car.signals;
        let switch = match signal {
            CarSignal::Brake => &mut next.brake,
            CarSignal::Headlights => &mut next.headlights,
            CarSignal::Horn => &mut next.horn,
        };
        if *switch == on {
            if signal == CarSignal::Brake {
                self.sedan.as_mut().ok_or(Error::Index)?.signals.brake_veto = false;
            }
            return Ok(());
        }
        *switch = on;
        let report = car.signal_body(signal, next)?;
        let event = Event {
            session,
            action: Action::CarSignal {
                vehicle,
                signal,
                on,
            },
        };
        if (signal == CarSignal::Brake && next.brake_veto)
            || !self.events.permits(event, Edit::None)
        {
            let correction = car.signal_body(signal, car.signals)?;
            let delivered = actor.mailbox.inventory(correction, 0);
            if signal == CarSignal::Brake {
                self.sedan.as_mut().ok_or(Error::Index)?.signals.brake_veto = true;
            }
            return delivered.then_some(()).ok_or(Error::Length);
        }
        self.sedan.as_mut().ok_or(Error::Index)?.signals = next;
        let brake = (signal != CarSignal::Horn).then_some(next.brake);
        self.car_report(report, None, brake);
        self.events.emit(Outcome::Applied(event));
        Ok(())
    }

    /// Applies `setting` only to the car driven by `session`.
    ///
    /// # Errors
    ///
    /// Rejects missing authority, unavailable power or an undeliverable response.
    fn heater_request(
        &mut self,
        session: SessionId,
        setting: protocol::vehicles::heater::Heater,
    ) -> Result<(), Error> {
        let vehicle = self.sedan.as_ref().ok_or(Error::Index)?.id();
        let (car, actor, rider) = self.car_actor(session, vehicle)?;
        if car.driver() != Some((session, rider.player, actor.id))
            || actor.mailbox.tx.capacity() == 0
            || setting.active && car.engine != EngineState::Running
        {
            return Err(Error::Field);
        }
        let current = car.heater.unwrap_or_default();
        if current == setting {
            return Ok(());
        }
        let report = car.update().encode_heater(setting)?;
        let event = Event {
            session,
            action: Action::CarHeater { vehicle, setting },
        };
        if !self.events.permits(event, Edit::None) {
            return actor
                .mailbox
                .inventory(car.update().encode_heater(current)?.into(), 0)
                .then_some(())
                .ok_or(Error::Length);
        }
        self.sedan.as_mut().ok_or(Error::Index)?.heater = Some(setting);
        self.car_control(report.into(), None);
        self.events.emit(Outcome::Applied(event));
        Ok(())
    }

    /// Releases the previous driver's momentary switches, excluding a departing `skip`.
    ///
    /// This is mandatory cleanup after a seat transition. It never invokes a policy.
    pub(super) fn release_signals(&mut self, skip: Option<SessionId>) {
        let Some(car) = &mut self.sedan else { return };
        let previous = car.signals;
        car.signals = Signals {
            headlights: previous.headlights,
            ..Signals::default()
        };
        let brake = previous.brake.then(|| car.light_body(car.signals));
        let horn = previous
            .horn
            .then(|| car.signal_body(CarSignal::Horn, car.signals));
        for (report, indication) in [(brake, Some(false)), (horn, None)] {
            match report {
                Some(Ok(body)) => self.car_report(body, skip, indication),
                Some(Err(error)) => {
                    tracing::error!(%error, "could not project released driver switch")
                }
                None => {}
            }
        }
    }
}
