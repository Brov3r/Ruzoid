//! Tick-owned controls, visibility and private corrections for the running CarNormal.

mod cabin;
mod engine;

mod motion;
mod signals;
mod sound;

use protocol::vehicles::updates::EngineState;
/// Per-listener sound baseline for a single admitted generation.
pub(in crate::udp::replication) use sound::Sound;

use super::{
    Action, Body, Channel, Edit, Error, Event, Hub, Instant, Mode, OnlineId, Outcome, Presence,
    SessionId,
};
use crate::vehicles::sedan::{Bindings, Saved};
use protocol::{
    equipment::Packet,
    objects::VehicleId,
    vehicles::{
        car,
        doors::{Panel, PanelRequest, PassengerRequest},
        seats::{Action as Transition, Change, Inside, Seat},
        updates::{Authority, Door, Update},
    },
};
use world::{simulation::PlayerId, vehicles::geometry::CarNormal};

/// A seat reservation exists for exactly one admitted connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rider {
    /// Tick generation bound to this seat.
    session: SessionId,
    /// Permanent owner of the saved passenger location.
    player: PlayerId,
    /// Connection-assigned identifier used by other clients.
    online: OnlineId,
    /// Whether this passenger has already completed the named inside placement.
    placed: bool,
}

/// Mutable state shared only inside the tick loop.
pub(in crate::udp) struct Sedan {
    /// Latest location and reset-specific instance identifiers.
    saved: Saved,
    /// World dictionary IDs of installed components.
    bindings: Bindings,
    /// Current occupants in declaration order.
    riders: [Option<Rider>; 4],
    /// Session-scoped door positions in the same order as seats.
    doors: [bool; 4],
    /// Open hood and trunk in that order. Both close on a cold start.
    panels: [bool; 2],
    /// Lock on the closed trunk of the hotwired vehicle.
    trunk_locked: bool,
    /// Dashboard and pedal indications retained across visibility changes.
    signals: signals::Signals,
    /// Last heater setting, absent until the first accepted adjustment.
    heater: Option<protocol::vehicles::heater::Heater>,
    /// Monotonic time base shared with client time synchronization.
    origin: Instant,
    /// Last time a periodic seat snapshot was scheduled.
    refreshed: Instant,
    /// A newer pose awaits admission to the checkpoint queue.
    dirty: bool,
    /// Running state including in-progress manual transitions.
    engine: EngineState,
    /// Time of entry to the current engine state.
    since: Instant,
    /// A seated driver has been granted physics authority.
    controlled: bool,
    /// Sound parameters from the most recent validated driver update.
    wheels: sound::Wheels,
    /// Vertical position used for incremental client updates only.
    height: f32,
}

/// Current vehicle geometry and network projections derived from a single pose.
impl Sedan {
    /// Installs a restored `saved` car using `bindings` and the game clock `origin`.
    pub(in crate::udp) fn new(saved: Saved, bindings: Bindings, origin: Instant) -> Self {
        Self {
            saved,
            bindings,
            origin,
            wheels: sound::Wheels::default(),
            refreshed: origin,
            engine: EngineState::Idle,
            since: origin,
            controlled: false,
            dirty: false,
            height: car::HEIGHT,
            riders: [None; 4],
            doors: [false; 4],
            panels: [false; 2],
            trunk_locked: false,
            signals: signals::Signals::default(),
            heater: None,
        }
    }

    /// Returns the active driver generation, persistent owner and public identity.
    pub(super) fn driver(&self) -> Option<(SessionId, PlayerId, OnlineId)> {
        self.riders[0].map(|r| (r.session, r.player, r.online))
    }

    /// Identifies the driver only while this generation holds a physics grant.
    pub(super) fn controlled_driver(&self) -> Option<(SessionId, PlayerId, OnlineId)> {
        self.driver().filter(|_| self.controlled)
    }

    /// Returns this vehicle's reset-local identity.
    pub(in crate::udp::replication) fn id(&self) -> VehicleId {
        self.saved.id
    }

    /// Returns the active XY center for visibility decisions.
    pub(in crate::udp::replication) fn position(&self) -> [f32; 2] {
        self.saved.pose.position()
    }

    /// Returns the model transform at the last accepted ground position.
    ///
    /// # Errors
    ///
    /// Rejects an invalid position or normalized heading.
    fn geometry(&self) -> Result<CarNormal, Error> {
        let [x, y] = self.position();
        let [qy, qw] = self.saved.pose.heading();
        CarNormal::new([x, y, 0.0], [0., qy, 0., qw]).ok_or(Error::Field)
    }

    /// Returns the ground approach center of the hood (`front`) or trunk.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent ground coordinates or heading.
    pub(in crate::udp::replication) fn panel_center(&self, front: bool) -> Result<[f32; 3], Error> {
        Ok(self.geometry()?.panel_center(front))
    }

    /// Checks the current `windows` and door edges from `actor` to the requested area.
    ///
    /// Call after [Self::cargo_access] authorizes the `request` for `session`.
    /// A seated player uses the cabin instead of an exterior approach.
    pub(in crate::udp::replication) fn cargo_clear(
        &self,
        session: SessionId,
        windows: &super::windows::Changes,
        actor: &Presence,
        request: protocol::objects::VehicleTransfer,
    ) -> bool {
        if request.part == 1 {
            return self
                .panel_center(false)
                .is_ok_and(|to| windows.clear_reach(actor.position, to));
        }
        let seat = match request.part {
            2..=5 => u8::try_from(request.part - 2).ok(),
            6 => Some(1),
            _ => return false,
        };
        self.rider(session).is_some()
            || self.geometry().is_ok_and(|model| {
                seat.and_then(|n| model.seat(n))
                    .is_some_and(|place| windows.clear_reach(actor.position, place.center))
            })
    }

    /// Returns a connection's place in this car, if occupied by `session`.
    fn rider(&self, session: SessionId) -> Option<(Seat, Rider)> {
        self.riders
            .iter()
            .zip(0_u8..)
            .find_map(|(&value, n)| value.filter(|r| r.session == session).map(|r| (Seat(n), r)))
    }

    /// Returns the current millisecond count in the clock reply domain.
    fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Checks the current compartment and approach for a parsed `request`.
    ///
    /// The `actor` belongs to `session`. Cargo access uses the current vehicle
    /// position and installed part, never the character's claimed coordinates.
    pub(in crate::udp::replication) fn cargo_access(
        &self,
        session: SessionId,
        actor: &Presence,
        request: protocol::objects::VehicleTransfer,
    ) -> bool {
        let [x, y] = self.position();
        let tile = |value: i32| u16::try_from(value).ok().map(f32::from);
        if !actor.car_known
            || actor.changes.is_none()
            || actor.mailbox.tx.capacity() < 4
            || request.vehicle != self.id()
            || !self.saved.pose.stopped()
            || request.square.z != 0
            || actor.position[2].floor() != 0.0
            || tile(request.square.x) != Some(x.floor())
            || tile(request.square.y) != Some(y.floor())
            || (actor.position[0] - x).hypot(actor.position[1] - y) > 5.0
        {
            return false;
        }
        let Ok(model) = self.geometry() else {
            return false;
        };
        let held = self.rider(session);
        if let Some((_, rider)) = held
            && (rider.online != actor.id
                || actor
                    .inventory
                    .as_ref()
                    .is_none_or(|(owner, _)| *owner != rider.player))
        {
            return false;
        }
        let through = |n: u8| {
            self.doors.get(usize::from(n)) == Some(&true) && model.in_area(n, actor.position)
        };
        match request.part {
            1 => {
                held.is_none()
                    && self.panels[1]
                    && !self.trunk_locked
                    && model.at_panel(false, actor.position)
            }
            6 => held.map_or_else(|| through(1), |(seat, _)| seat.0 < 2),
            2..=5 => {
                let Ok(seat) = u8::try_from(request.part - 2) else {
                    return false;
                };
                if request.deposit
                    && self
                        .riders
                        .get(usize::from(seat))
                        .is_some_and(Option::is_some)
                {
                    return false;
                }
                held.map_or_else(
                    || through(seat),
                    |(from, _)| from.0 == seat || CarNormal::can_switch(from.0, seat),
                )
            }
            _ => false,
        }
    }

    /// Returns the current doors, authority and installed `cargo` in one initial snapshot.
    ///
    /// # Errors
    ///
    /// Rejects invalid typed components, missing registry entries or inconsistent occupants.
    fn full(&self, cargo: &[Vec<protocol::character::Clothing>; 6]) -> Result<Body, Error> {
        let records = cargo
            .each_ref()
            .map(|slot| slot.iter().map(|item| item.item()).collect::<Vec<_>>());
        let mut contents = [car::Cargo::default(); 6];
        for ((target, items), source) in contents.iter_mut().zip(&records).zip(cargo) {
            target.items = items;
            target.weight = source
                .iter()
                .map(|v| f32::from(v.weight_milli()) / 1000.0)
                .sum();
        }
        let mut model = self.saved.model();
        model.doors_open = self.doors;
        model.passengers = self.riders.map(|r| r.map(|p| p.online));
        model.engine_running = self.engine == EngineState::Running;
        model.driver_authority = model.passengers[0].filter(|_| self.controlled);
        model
            .encode_with_climate(
                |name| self.bindings.get(name).copied(),
                self.saved.charge,
                car::Switches {
                    hood: self.panels[0],
                    trunk: self.panels[1],
                    trunk_locked: self.trunk_locked,
                    headlights: self.signals.headlights,
                    horn: self.signals.horn,
                },
                contents,
                self.heater,
            )
            .map(Into::into)
    }

    /// Builds an incremental update at the current physics position.
    fn update(&self) -> Update {
        let [x, y] = self.position();
        Update::new(self.id(), [x, y, self.height])
    }

    /// Encodes `riders` with an optional control refresh when `authority` changes.
    ///
    /// # Errors
    ///
    /// Rejects unsupported IDs and conflicting passenger assignments.
    fn seats(&self, riders: [Option<Rider>; 4], authority: bool) -> Result<Body, Error> {
        let mut update = self.update();
        let occupants = riders.map(|r| r.map(|p| p.online));
        update.passengers = Some(occupants);
        if authority {
            update.authority = Some(
                occupants[0]
                    .filter(|_| self.engine == EngineState::Running)
                    .map_or(Authority::Server, Authority::Driver),
            );
        }
        update.encode().map(Into::into)
    }
}

/// Publishes initial snapshots, movement and ordered control changes only to relevant peers.
impl Hub {
    /// Returns the latest unsent pose once a checkpoint slot is reserved.
    pub(in crate::udp) fn take_sedan_save(&mut self) -> Option<Saved> {
        let sedan = self.sedan.as_mut()?;
        std::mem::take(&mut sedan.dirty).then_some(sedan.saved)
    }

    /// Reports an accepted location still waiting for the storage worker.
    pub(in crate::udp) fn sedan_dirty(&self) -> bool {
        self.sedan.as_ref().is_some_and(|s| s.dirty)
    }

    /// Reports whether `session` must use vehicle positions instead of foot movement.
    pub(in crate::udp) fn riding(&self, session: SessionId) -> bool {
        self.sedan
            .as_ref()
            .is_some_and(|car| car.rider(session).is_some())
    }

    /// Checks that `tile` remains outside the active car's occupied footprint.
    pub(in crate::udp::replication) fn car_clear(&self, tile: [i32; 2]) -> bool {
        let Some(car) = &self.sedan else {
            return true;
        };
        let [Ok(x), Ok(y)] = tile.map(u16::try_from) else {
            return false;
        };
        car.geometry()
            .is_ok_and(|model| !model.contains([f32::from(x) + 0.5, f32::from(y) + 0.5, 0.0]))
    }

    /// Resolves an authenticated `session` against its introduced `id` and current range.
    ///
    /// # Errors
    ///
    /// Rejects stale generations, missing inventory, unknown vehicle or loss of visibility.
    fn car_actor(
        &self,
        session: SessionId,
        id: VehicleId,
    ) -> Result<(&Sedan, &Presence, Rider), Error> {
        let sedan = self
            .sedan
            .as_ref()
            .filter(|s| s.id() == id)
            .ok_or(Error::Index)?;
        let actor = self
            .members
            .get(&session)
            .filter(|p| p.changes.is_some() && p.car_known)
            .ok_or(Error::Index)?;
        let (owner, _) = actor.inventory.as_ref().ok_or(Error::Index)?;
        if !self.index.contains_point(session, sedan.position()) || actor.position[2].floor() != 0.0
        {
            return Err(Error::Index);
        }
        Ok((
            sedan,
            actor,
            Rider {
                session,
                player: *owner,
                online: actor.id,
                placed: false,
            },
        ))
    }

    /// Relays passenger `body` from `session` to its current driver only.
    ///
    /// The mask is client streaming information. It cannot change server map
    /// readiness, physics authority or any other passenger's state.
    ///
    /// # Errors
    ///
    /// Rejects unsupported slots, stale passengers, distant centers, missing
    /// or changed drivers, invalid fields or a full private mailbox.
    pub(super) fn passenger_grid(&self, session: SessionId, body: &[u8]) -> Result<(), Error> {
        use protocol::reference::{
            self, Direction,
            Value::{I16, I32, I64},
        };
        let id = self.sedan.as_ref().ok_or(Error::Index)?.id();
        let (car, _, _) = self.car_actor(session, id)?;
        let (seat, _) = car
            .rider(session)
            .filter(|(seat, _)| seat.0 != 0)
            .ok_or(Error::Index)?;
        let (driver, owner, online) = car.driver().ok_or(Error::Index)?;
        let (_, viewer, active) = self.car_actor(driver, id)?;
        if driver == session || (active.player, active.online) != (owner, online) {
            return Err(Error::Index);
        }
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let &[I32(0), I32(x), I32(y), I64(loaded)] = fields.as_slice() else {
            return Err(Error::Field);
        };
        for (center, position) in [x, y].into_iter().zip(car.position()) {
            let chunk = u16::try_from(center).map_err(|_| Error::Index)?;
            if chunk >= 8192 || (f32::from(chunk) - (position / 8.).floor()).abs() > 3.0 {
                return Err(Error::Index);
            }
        }
        let response = reference::encode(
            80,
            Direction::Server,
            &[
                I16(id.0),
                I32(i32::from(seat.0)),
                I32(x),
                I32(y),
                I64(loaded),
            ],
        )
        .map_err(|_| Error::Field)?;
        viewer.mailbox.private_reply(response.into())
    }

    /// Sends one ordered `body` to introduced viewers, except optional `skip`.
    ///
    /// A full queue invalidates the introduction so the next projection restores it.
    fn car_control(&mut self, body: Body, skip: Option<SessionId>) {
        self.car_report(body, skip, None);
    }

    /// Sends `body` except to `skip` and records a delivered `brake` indication.
    fn car_report(&mut self, body: Body, skip: Option<SessionId>, brake: Option<bool>) {
        let Some(sedan) = &self.sedan else {
            return;
        };
        for (&key, viewer) in &mut self.members {
            if Some(key) != skip
                && viewer.car_known
                && viewer.changes.is_some()
                && self.index.contains_point(key, sedan.position())
            {
                if !viewer.mailbox.inventory(body.clone(), 0) {
                    viewer.car_known = false;
                    tracing::trace!(client_id = key.0, "rescheduling complete car snapshot");
                } else if let Some(on) = brake {
                    viewer.car_braking = on;
                }
            }
        }
    }

    /// Projects one full record on entry or approach, then seat changes once a second at `now`.
    ///
    /// No bytes are built when no viewer needs a snapshot. All eligible peers
    /// share the same immutable output for this tick.
    pub(in crate::udp) fn publish_sedan(&mut self, now: Instant) {
        self.advance_engine(now);
        let Some(sedan) = &mut self.sedan else {
            return;
        };
        let refresh = now.saturating_duration_since(sedan.refreshed).as_secs() >= 1;
        if refresh {
            sedan.refreshed = now;
        }
        let mut full = None;
        let mut periodic = None;
        let mut lights = None;
        for (&session, viewer) in &mut self.members {
            if viewer.changes.is_none() {
                continue;
            }
            if !self.index.contains_point(session, sedan.position()) {
                viewer.car_known = false;
                continue;
            }
            let needs_lights = !viewer.car_known && (sedan.signals.brake || viewer.car_braking);
            if viewer.mailbox.tx.capacity() < 1 + usize::from(needs_lights) {
                continue;
            }
            let result = if !viewer.car_known {
                full.get_or_insert_with(|| sedan.full(&self.items.cargo))
            } else if refresh {
                periodic.get_or_insert_with(|| sedan.seats(sedan.riders, false))
            } else {
                continue;
            };
            match result {
                Ok(body) => {
                    viewer.car_known = viewer.mailbox.inventory(body.clone(), 0);
                    if viewer.car_known && needs_lights {
                        match lights.get_or_insert_with(|| sedan.light_body(sedan.signals)) {
                            Ok(update) => {
                                viewer.car_known = viewer.mailbox.inventory(update.clone(), 0);
                                if viewer.car_known {
                                    viewer.car_braking = sedan.signals.brake;
                                }
                            }
                            Err(error) => {
                                tracing::error!(vehicle_id=sedan.id().0, %error, "invalid initial car lights");
                                viewer.changes = None;
                            }
                        }
                    }
                }
                Err(error) => {
                    tracing::error!(vehicle_id=sedan.id().0, %error,"failed to project the running car");
                    viewer.changes = None;
                }
            }
        }
    }
}
