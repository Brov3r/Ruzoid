//! Installed passenger doors, session-bound seat changes and inside placement.

use super::*;
use crate::udp::replication::items::fresh;

/// A validated passenger door or exterior panel with a model-local destination.
#[derive(Clone, Copy)]
enum Access {
    /// An installed passenger seat.
    Seat(Seat),
    /// An independently operated hood or trunk.
    Panel(Panel),
    /// Working lock on the installed trunk lid.
    TrunkLock,
}

/// Performs one validated cabin action at the tick owner.
impl Hub {
    /// Returns whether `actor` can reach the exterior point of `seat` in `car`.
    fn beside(&self, car: &CarNormal, seat: Seat, actor: &Presence) -> bool {
        car.seat(seat.0).is_some_and(|location| {
            let [x, y, z] = actor.position;
            let [dx, dy, floor] = location.outside;
            z.floor() == floor
                && (x - dx).hypot(y - dy) <= 2.0
                && self.windows.clear_reach(actor.position, location.outside)
        })
    }

    /// Operates a supported door or panel in the complete `body` for `session`.
    ///
    /// # Errors
    ///
    /// Rejects uninstalled parts, stale actions, forged actors, excessive range,
    /// simultaneous actions and insufficient capacity for the entire reply.
    pub(in crate::udp::replication) fn sedan_door(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let (vehicle, who, action, desired, target) = if let Ok(r) = PassengerRequest::decode(body)
        {
            (r.vehicle, r.actor, r.action, r.open, Access::Seat(r.seat))
        } else if let Ok(r) = protocol::vehicles::doors::LockRequest::decode(body) {
            (r.vehicle, r.actor, r.action, r.locked, Access::TrunkLock)
        } else {
            let r = PanelRequest::decode(body)?;
            (r.vehicle, r.actor, r.action, r.open, Access::Panel(r.panel))
        };
        let (car, actor, _) = self.car_actor(session, vehicle)?;
        if who != actor.id
            || !fresh(actor, action, false)
            || self.items.has_pending(session)
            || self.windows.timed(session)
            || actor.mailbox.tx.capacity() < 3
            || !car.saved.pose.stopped()
        {
            return Err(Error::Field);
        }
        let mut state = car.update();
        let (current, body, decision) = match target {
            Access::Seat(seat) => {
                let allowed = match car.rider(session) {
                    Some((held, _)) => held == seat,
                    None => self.beside(&car.geometry()?, seat, actor),
                };
                if !allowed {
                    return Err(Error::Field);
                }
                let current = *car.doors.get(usize::from(seat.0)).ok_or(Error::Index)?;
                state.door = Some(Door {
                    seat,
                    open: desired,
                });
                (
                    current,
                    state.encode()?,
                    Action::CarDoor {
                        vehicle,
                        reference: action,
                        seat,
                        open: desired,
                    },
                )
            }
            Access::TrunkLock => {
                let inside = car.rider(session).is_some();
                if car.panels[1]
                    || !inside
                        && (!desired
                            || !car.geometry()?.at_panel(false, actor.position)
                            || !self
                                .windows
                                .clear_reach(actor.position, car.panel_center(false)?))
                {
                    return Err(Error::Field);
                }
                (
                    car.trunk_locked,
                    state.encode_trunk_lock(desired)?,
                    Action::CarTrunkLock {
                        vehicle,
                        reference: action,
                        locked: desired,
                    },
                )
            }
            Access::Panel(panel) => {
                if (panel == Panel::Trunk && car.trunk_locked)
                    || car.rider(session).is_some()
                    || !car
                        .geometry()?
                        .at_panel(panel == Panel::Hood, actor.position)
                    || !self
                        .windows
                        .clear_reach(actor.position, car.panel_center(panel == Panel::Hood)?)
                {
                    return Err(Error::Field);
                }
                let current = car.panels[usize::from(panel == Panel::Trunk)];
                (
                    current,
                    state.encode_panel(panel, desired)?,
                    Action::CarPanel {
                        vehicle,
                        reference: action,
                        panel,
                        open: desired,
                    },
                )
            }
        };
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
        let unlock = matches!(target, Access::TrunkLock) && !desired;
        let accept = timed(Some(if unlock { 20 } else { 0 }))?;
        let done = timed(None)?;
        let update = Body::from(body);
        let event = Event {
            session,
            action: decision,
        };
        let allowed = current == desired || self.events.permits(event, Edit::None);
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        actor.completed[0] = Some(action);
        if !allowed {
            return Self::refuse(actor, action, false);
        }
        if current != desired {
            let car = self.sedan.as_mut().ok_or(Error::Index)?;
            match target {
                Access::Seat(seat) => {
                    *car.doors.get_mut(usize::from(seat.0)).ok_or(Error::Index)? = desired
                }
                Access::TrunkLock => car.trunk_locked = desired,
                Access::Panel(panel) => car.panels[usize::from(panel == Panel::Trunk)] = desired,
            }
        }
        if !actor.mailbox.inventory(accept, 1) || !actor.mailbox.inventory(done, 1) {
            actor.changes = None;
            tracing::debug!(client_id = session.0, "vehicle door receipt not delivered");
        }
        self.car_control(update, None);
        if current != desired {
            self.events.emit(Outcome::Applied(event));
        }
        Ok(())
    }

    /// Sends the inverse of `change` to `owner` after a failed prediction.
    ///
    /// # Errors
    ///
    /// Rejects an unrepresentable transition or a full private mailbox.
    fn undo_seat(owner: &Presence, change: Change) -> Result<(), Error> {
        let action = match change.action {
            Transition::Enter { to } => Transition::Exit { from: to },
            Transition::Switch { from, to } => Transition::Switch { from: to, to: from },
            Transition::Exit { .. } => return Err(Error::Field),
        };
        let correction = Change { action, ..change }.encode(owner.id)?;
        owner
            .mailbox
            .inventory(correction.into(), 0)
            .then_some(())
            .ok_or(Error::Length)
    }

    /// Routes a checked seat `body` for `session` to the installed or static fleet.
    ///
    /// # Errors
    ///
    /// Rejects an invalid vehicle, session, source place or malformed request.
    pub(in crate::udp::replication::services) fn seat_request(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let change = Change::decode(body)?;
        if self
            .sedan
            .as_ref()
            .is_none_or(|car| car.id() != change.vehicle)
        {
            return self.correct_seat(session, body);
        }
        self.change_seat(session, change, false)
    }

    /// Checks the path from `inside` to `exit`, excluding the occupied sedan.
    fn cabin_path(&self, inside: [f32; 3], exit: [f32; 3]) -> bool {
        (!self.mapped()
            || world::geometry::collision::walk(inside, exit, |square| self.surface(square)))
            && !self.vehicles.blocks_step(None, inside, exit)
    }

    /// Changes a validated seat for `session` according to `change`.
    ///
    /// A `leaving` generation is removed regardless of pending actions and
    /// queue pressure. An ordinary exit is also mandatory after ownership checks.
    ///
    /// # Errors
    ///
    /// Rejects stale identities, invalid ordinals and unavailable projections.
    fn change_seat(
        &mut self,
        session: SessionId,
        change: Change,
        leaving: bool,
    ) -> Result<(), Error> {
        let car = self
            .sedan
            .as_ref()
            .filter(|s| s.id() == change.vehicle)
            .ok_or(Error::Index)?;
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        let model = car.geometry()?;
        let current = car.rider(session);
        let mut riders = car.riders;
        let event = Event {
            session,
            action: Action::CarSeat(change),
        };
        let exit = matches!(change.action, Transition::Exit { .. });
        let mut redirected = false;
        let (rider, position) = match change.action {
            Transition::Exit { from } => {
                let (_, rider) = current
                    .filter(|(held, _)| *held == from)
                    .ok_or(Error::Index)?;
                let place = model.seat(from.0).ok_or(Error::Index)?;
                *riders.get_mut(usize::from(from.0)).ok_or(Error::Index)? = None;
                // Releasing authority is mandatory. A blocked door cannot
                // project a passenger through terrain, including on logout.
                let position = if self.cabin_path(place.inside, place.exit) {
                    place.exit
                } else {
                    redirected = true;
                    (0_u8..)
                        .zip(riders.iter())
                        .find_map(|(seat, other)| {
                            if other.is_some()
                                || !CarNormal::can_switch(from.0, seat)
                                || !self.items.seat_available(seat)
                            {
                                return None;
                            }
                            let alternate = model.seat(seat)?;
                            (self.cabin_path(place.inside, alternate.inside)
                                && self.cabin_path(alternate.inside, alternate.exit))
                            .then_some(alternate.exit)
                        })
                        .unwrap_or(place.inside)
                };
                (rider, position)
            }
            Transition::Enter { to } | Transition::Switch { to, .. } => {
                let (_, _, mut rider) = self.car_actor(session, change.vehicle)?;
                let place = model.seat(to.0).ok_or(Error::Index)?;
                let allowed = match change.action {
                    Transition::Enter { .. } => {
                        if current.is_some() {
                            return Err(Error::Field);
                        }
                        !self.vehicles.is_seated(rider.player)
                            && self.beside(&model, to, actor)
                            && car.doors.get(usize::from(to.0)) == Some(&true)
                            && self.cabin_path(place.inside, place.exit)
                    }
                    Transition::Switch { from, .. } => {
                        if !current.is_some_and(|(held, _)| held == from) {
                            return Err(Error::Index);
                        }
                        *riders.get_mut(usize::from(from.0)).ok_or(Error::Index)? = None;
                        rider.placed = true;
                        CarNormal::can_switch(from.0, to.0)
                    }
                    Transition::Exit { .. } => return Err(Error::Field),
                };
                let target = riders.get_mut(usize::from(to.0)).ok_or(Error::Index)?;
                if !allowed
                    || target.is_some()
                    || !self.items.seat_available(to.0)
                    || !car.saved.pose.stopped()
                    || self.items.has_pending(session)
                    || self.windows.timed(session)
                    || actor.mailbox.deal.is_some()
                    || actor.mailbox.tx.capacity() < 2
                {
                    return Self::undo_seat(actor, change);
                }
                *target = Some(rider);
                (rider, place.inside)
            }
        };
        let changed_driver = riders[0] != car.riders[0];
        let notification = change.encode(actor.id)?.into();
        let update = car.seats(riders, changed_driver)?;
        let hands = if exit && !leaving {
            actor
                .inventory
                .as_ref()
                .map(|(_, inv)| inv.sync_public_hands(actor.id))
                .transpose()?
        } else {
            None
        };
        if !exit && !self.events.permits(event, Edit::None) {
            return Self::undo_seat(actor, change);
        }
        let car = self.sedan.as_mut().ok_or(Error::Index)?;
        car.riders = riders;
        if changed_driver {
            car.wheels = sound::Wheels::default();
            car.controlled = car.engine == EngineState::Running && car.driver().is_some();
            car.saved.pose = car.saved.pose.grant(car.now_ms());
        }
        self.project_rider(rider, position);
        let skip = leaving.then_some(session);
        self.car_control(notification, skip);
        self.car_control(update, skip);
        if changed_driver {
            self.release_signals(skip);
        }
        if let Some(hands) = hands {
            self.nearby(session, rider.online, hands, Mode::Ordered(Channel(0)));
        }
        if !leaving {
            if redirected {
                self.correct_position(session, position);
            }
            self.events.emit(Outcome::Applied(event));
        }
        Ok(())
    }

    /// Releases the seat and any control grant before `session` disappears.
    pub(in crate::udp) fn depart_sedan(&mut self, session: SessionId) {
        let Some(car) = &self.sedan else {
            return;
        };
        let Some((from, _)) = car.rider(session) else {
            return;
        };
        let change = Change {
            vehicle: car.id(),
            action: Transition::Exit { from },
        };
        if let Err(error) = self.change_seat(session, change, true) {
            tracing::error!(client_id=session.0,%error,"could not publish passenger departure");
            if let Some(car) = &mut self.sedan
                && let Some(place) = car.riders.get_mut(usize::from(from.0))
            {
                *place = None;
                if from.0 == 0 {
                    car.controlled = false;
                    self.release_signals(Some(session));
                }
            }
        }
    }

    /// Confirms `session`'s one named inside position from a complete `body`.
    ///
    /// # Errors
    ///
    /// Rejects an unsupported script key, missing vehicle or mismatched passenger.
    pub(in crate::udp::replication::services) fn inside_car(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let request = Inside::decode(body)?;
        let (car, _, _) = self.car_actor(session, request.vehicle)?;
        let (seat, mut rider) = car
            .rider(session)
            .filter(|(seat, _)| *seat == request.seat)
            .ok_or(Error::Index)?;
        if rider.placed {
            return Ok(());
        }
        let position = car.geometry()?.seat(seat.0).ok_or(Error::Index)?.inside;
        let event = Event {
            session,
            action: Action::CarInside(request),
        };
        let pending = self
            .sedan
            .as_mut()
            .and_then(|s| s.riders.get_mut(usize::from(seat.0)))
            .ok_or(Error::Index)?;
        if !self.events.permits(event, Edit::None) {
            return Ok(());
        }
        rider.placed = true;
        *pending = Some(rider);
        self.project_rider(rider, position);
        let placement = Body::from(body);
        for (&peer, viewer) in &self.members {
            if peer != session && viewer.car_known && self.index.visible(peer, session) {
                viewer.mailbox.send(
                    placement.clone(),
                    Mode::Reliable,
                    Some((rider.online, session)),
                );
            }
        }
        self.events.emit(Outcome::Applied(event));
        Ok(())
    }
}
