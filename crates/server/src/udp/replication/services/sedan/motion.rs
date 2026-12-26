//! Only the current driver can advance the shared four-wheel simulation.

use super::*;
use protocol::vehicles::motion::{Delivery, Motion};

/// Checks local mechanical bounds in addition to the codec's finite-number checks.
///
/// These limits on `sample` keep extreme values away from peer interpolation.
/// They do not establish road collision or reproduce a physics engine.
fn bounded(sample: &Motion) -> bool {
    sample.force.abs() <= 100_000.0
        && sample.velocity.iter().all(|v| v.abs() <= 60.0)
        && (0.0..=15_000.0).contains(&sample.engine_speed)
        && (0.0..=1.0).contains(&sample.throttle)
        && sample.wheels.iter().all(|w| {
            w.steering.abs() <= 2.0
                && w.rotation.abs() <= 10_000_000.0
                && (0.0..=1.0).contains(&w.skid)
                && w.suspension.abs() <= 2.0
        })
}

/// Moves confirmed occupants on vehicle updates instead of trusting their foot reports.
impl Hub {
    /// Tests the complete foot segment from `from` to `to` against current vehicle poses.
    pub(in crate::udp::replication) fn vehicle_blocks(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        let Ok(sedan) = self.sedan.as_ref().map(Sedan::geometry).transpose() else {
            return true;
        };
        self.vehicles.blocks_step(sedan, from, to)
    }

    /// Projects `rider` to a model-derived `position`, refreshing visibility and checkpoint input.
    pub(super) fn project_rider(&mut self, rider: Rider, position: [f32; 3]) {
        let session = rider.session;
        let Some(member) = self.members.get_mut(&session) else {
            return;
        };
        let previous = std::mem::replace(&mut member.position, position);
        member.running = false;
        member.intro = None;
        member.glass_step = None;
        member.climb = None;
        member.motion.send_replace(None);
        self.rider_moves.push((rider.player, session, position));
        if previous != position {
            let changes = self.index.upsert(session, position, member.width);
            self.visible_floor(session, Some(previous));
            self.revisit_stations(session);
            self.notify(changes);
            self.recheck_trade(session);
        }
    }

    /// Accepts one ordered-in-time owner sample in `body` for `session`.
    ///
    /// Both delivery modes use a single timestamp and travel budget. The
    /// proposal remains separate until the event decision succeeds.
    ///
    /// # Errors
    ///
    /// Rejects stale clocks, unassigned drivers, unsupported wheel layouts,
    /// implausible travel, failure of seat geometry or malformed fields.
    pub(in crate::udp::replication::services) fn car_motion(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let sample = Motion::decode(body)?;
        let (car, _, rider) = self.car_actor(session, sample.vehicle)?;
        if car.controlled_driver() != Some((session, rider.player, rider.online))
            || !bounded(&sample)
        {
            return Err(Error::Field);
        }
        let next = car
            .saved
            .pose
            .propose(
                car.now_ms(),
                sample.time_ms,
                sample.position,
                sample.rotation,
                sample.speed_kmh,
            )
            .ok_or(Error::Field)?;
        let [x, y] = next.position();
        let [qy, qw] = next.heading();
        let model = CarNormal::new([x, y, 0.0], [0., qy, 0., qw]).ok_or(Error::Field)?;
        let mapped = self.mapped();
        if self
            .vehicles
            .blocks_drive(car.geometry()?, model, |square| {
                if mapped {
                    self.surface(square)
                } else {
                    // Isolated simulations have no installed terrain. Their
                    // explicit wrecks and committed furniture remain obstacles.
                    let mut surface = world::geometry::collision::Surface::default();
                    surface.tile.floor = true;
                    surface.tile.solid_trans = self.furniture_blocks(square);
                    Some(surface)
                }
            })
        {
            return Err(Error::Field);
        }
        let mut places = [None; 4];
        for ((target, passenger), ordinal) in places.iter_mut().zip(car.riders).zip(0_u8..) {
            let Some(passenger) = passenger else {
                continue;
            };
            if self.members.get(&passenger.session).is_none_or(|actor| {
                actor.id != passenger.online
                    || actor
                        .inventory
                        .as_ref()
                        .is_none_or(|(owner, _)| *owner != passenger.player)
            }) {
                return Err(Error::Index);
            }
            *target = Some((passenger, model.seat(ordinal).ok_or(Error::Index)?.inside));
        }
        let wheels = sound::Wheels::project(&sample)?;
        let reliable = sample.delivery == Delivery::Reliable;
        let event = Event {
            session,
            action: Action::CarMotion {
                vehicle: sample.vehicle,
                time_ms: sample.time_ms,
                reliable,
            },
        };
        let sedan = self.sedan.as_mut().ok_or(Error::Index)?;
        if !self.events.permits(event, Edit::None) {
            return Ok(());
        }
        sedan.saved.pose = next;
        sedan.dirty = true;
        sedan.height = sample.position[2];
        sedan.wheels = wheels;
        for (person, position) in places.into_iter().flatten() {
            self.project_rider(person, position);
        }
        let mode = if reliable {
            Mode::Reliable
        } else {
            Mode::Unreliable
        };
        let mut encoded = None;
        for (&peer, viewer) in &self.members {
            if peer != session
                && viewer.car_known
                && viewer.changes.is_some()
                && self.index.contains_point(peer, [x, y])
            {
                let update = encoded.get_or_insert_with(|| Body::from(body));
                viewer.mailbox.send(update.clone(), mode, None);
            }
        }
        self.events.emit(Outcome::Applied(event));
        Ok(())
    }
}
