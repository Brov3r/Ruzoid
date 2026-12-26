//! Private registration snapshots and vehicle relevance for confirmed viewers.

use super::{Channel, Duration, Error, Hub, Instant, Mode, Presence, SessionId};
use protocol::{
    objects::{Response, VehicleFlags, VehicleId},
    vehicles::wrecks::{Model, Wreck, empty_passengers},
};

/// Per-generation coalescing for stationary vehicles on loaded strips.
impl Presence {
    /// Queues `id` once. An overloaded viewer must rejoin for a fresh snapshot.
    pub(in crate::udp::replication) fn schedule_wreck(&mut self, id: i16) -> bool {
        if self.pending_wrecks.len() >= 512 && !self.pending_wrecks.contains(&id) {
            self.changes = None;
            return false;
        }
        self.pending_wrecks.insert(id);
        true
    }
}

/// Read-only views of the tick's saved registries.
impl Hub {
    /// Restates server control of a visible stationary wreck to the reporting driver.
    ///
    /// The client may predict local control as soon as it sends `body`. Only
    /// the active driver generation `session` may receive this correction.
    /// Neither a claim nor a release assigns physics to the sender.
    ///
    /// # Errors
    ///
    /// Rejects malformed reports, stale drivers, unknown or distant targets,
    /// mismatched player IDs and unavailable private delivery.
    pub(super) fn collision_report(&self, session: SessionId, body: &[u8]) -> Result<(), Error> {
        use protocol::{
            reference::{self, Direction, Value},
            vehicles::updates::{Authority, Update},
        };

        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let [Value::I16(id), Value::I16(player), Value::Bool(claim)] = fields.as_slice() else {
            return Err(Error::Field);
        };
        let viewer = self.members.get(&session).ok_or(Error::Index)?;
        let car = self.sedan.as_ref().ok_or(Error::Index)?;
        let (driver, owner, online) = car.controlled_driver().ok_or(Error::Index)?;
        if driver != session
            || viewer.id != online
            || viewer.changes.is_none()
            || !viewer.car_known
            || viewer
                .inventory
                .as_ref()
                .is_none_or(|(saved, _)| *saved != owner)
            || *player != if *claim { online.0 } else { -1 }
            || *id == car.id().0
            || self.vehicles.wreck(*id).is_none()
            || !viewer.wreck_refresh.iter().any(|(_, known)| known.0 == *id)
        {
            return Err(Error::Index);
        }
        let [x, y, z] = self.vehicles.get(*id).ok_or(Error::Index)?.position();
        let [cx, cy] = car.position();
        // WorldSimulation uses IsoMovingObject.DistTo (Manhattan distance).
        if z.floor() != 0.0
            || viewer.position[2].floor() != 0.0
            || !self.index.contains_point(session, [x, y])
            || (x - cx).abs() + (y - cy).abs() >= 16.0
        {
            return Err(Error::Index);
        }
        let mut correction = Update::new(VehicleId(*id), [x, y, 0.1]);
        correction.authority = Some(Authority::Server);
        viewer
            .mailbox
            .inventory(correction.encode()?.into(), 0)
            .then_some(())
            .ok_or(Error::Length)
    }

    /// Corrects a local occupied-seat prediction in `body` for `session` only.
    ///
    /// Saved seat names are resolved through the model's passenger array. A
    /// conflict can never grant a seat, publish an occupant or transfer control.
    ///
    /// # Errors
    ///
    /// Rejects stale sessions, invalid seat reports, unavailable owners,
    /// invisible vehicles, inconsistent sources and exhausted reply capacity.
    pub(super) fn correct_seat(&self, session: SessionId, body: &[u8]) -> Result<(), Error> {
        use protocol::vehicles::seats::{Action, Change};

        let request = Change::decode(body)?;
        let id = request.vehicle.0;
        let vehicle = self.vehicles.get(id).ok_or(Error::Index)?;
        let [x, y, z] = vehicle.position();
        let viewer = self.members.get(&session).ok_or(Error::Index)?;
        let (owner, _) = viewer.inventory.as_ref().ok_or(Error::Index)?;
        let in_view = |generation, player: &Presence| {
            player.changes.is_some()
                && player.position[2].floor() == z.floor()
                && self.index.contains_point(generation, [x, y])
        };
        if !in_view(session, viewer) {
            return Err(Error::Index);
        }
        let (destination, action) = match request.action {
            Action::Enter { to } if !self.vehicles.is_seated(*owner) => {
                (to, Action::Exit { from: to })
            }
            Action::Switch { from, to } if self.vehicles.passenger(id, from.0) == Some(*owner) => {
                (to, Action::Switch { from: to, to: from })
            }
            _ => return Err(Error::Field),
        };
        let Some(other) = self.vehicles.passenger(id, destination.0) else {
            return Ok(());
        };
        if other == *owner
            || !self.members.iter().any(|(&peer, passenger)| {
                passenger
                    .inventory
                    .as_ref()
                    .is_some_and(|(player, _)| *player == other)
                    && in_view(peer, passenger)
                    && self.index.visible(session, peer)
                    && self.index.visible(peer, session)
            })
        {
            return Err(Error::Index);
        }
        let correction = Change {
            vehicle: request.vehicle,
            action,
        }
        .encode(viewer.id)?;
        viewer
            .mailbox
            .tx
            .try_send(super::Notice {
                body: correction.into(),
                mode: Mode::Ordered(Channel(0)),
                subject: None,
            })
            .map_err(|_| Error::Length)
    }

    /// Offers the initial world registries after `session` joins the tick.
    ///
    /// Every supported vehicle is unlinked, even in a populated fleet.
    /// Only the first successful delivery offers the constraint map.
    pub(in crate::udp) fn initial_registries(&mut self, session: SessionId) {
        let Some(viewer) = self
            .members
            .get_mut(&session)
            .filter(|p| p.changes.is_some())
        else {
            return;
        };
        if !viewer.mailbox.towing_sent {
            match Response::EmptyTowing
                .encode()
                .and_then(|body| viewer.mailbox.private_reply(body.into()))
            {
                Ok(()) => viewer.mailbox.towing_sent = true,
                Err(error) => {
                    tracing::debug!(
                        client_id = session.0,
                        ?error,
                        "could not queue initial towing map"
                    );
                    viewer.changes = None;
                    return;
                }
            }
        }
        if self.factions.vacant() {
            match Response::EmptyMetadata.encode() {
                Ok(body) => viewer.mailbox.send(body.into(), Mode::Reliable, None),
                Err(error) => tracing::error!(?error, "could not encode initial world metadata"),
            }
        }
    }

    /// Checks the complete `body` for the requesting `session` before the first reply.
    ///
    /// Unknown IDs are silent. A full update requires a complete parked record.
    /// Each known out-of-range probe corrects only the sender's view.
    ///
    /// # Errors
    ///
    /// Rejects a stale session, malformed request or invalid vehicle identity.
    pub(super) fn vehicle_request(&mut self, session: SessionId, body: &[u8]) -> Result<(), Error> {
        let viewer = self.members.get_mut(&session).ok_or(Error::Index)?;
        for request in protocol::vehicles::requests(body)? {
            if let Some(car) = self.sedan.as_ref().filter(|car| car.id() == request.id) {
                if self.index.contains_point(session, car.position()) {
                    if request.flags == VehicleFlags::Full {
                        viewer.car_known = false;
                    }
                } else if request.flags != VehicleFlags::Full {
                    viewer.car_known = false;
                    let body = Response::VehicleRemove(request.id).encode()?;
                    viewer
                        .mailbox
                        .send(body.into(), Mode::Ordered(Channel(0)), None);
                }
                continue;
            }
            let Some(vehicle) = self.vehicles.get(request.id.0) else {
                continue;
            };
            let [x, y, _] = vehicle.position();
            let nearby = self.index.contains_point(session, [x, y]);
            if request.flags == VehicleFlags::Full {
                if nearby
                    && self.vehicles.wreck(request.id.0).is_some()
                    && !viewer.schedule_wreck(request.id.0)
                {
                    return Err(Error::Length);
                }
            } else if !nearby {
                viewer.wreck_refresh.retain(|(_, id)| *id != request.id);
                let body = Response::VehicleRemove(request.id).encode()?;
                viewer
                    .mailbox
                    .send(body.into(), Mode::Ordered(Channel(0)), None);
            }
        }
        Ok(())
    }

    /// Offers four full updates per generation per tick, rechecking range on delivery.
    ///
    /// A busy mailbox retains its queued IDs. Departed viewers lose their own
    /// pending set. The tick cannot publish a vehicle with just an identity.
    /// Publishes known models before spending any spare capacity on reports due at `now`.
    ///
    /// The queue is ordered by deadline. A busy tick never creates catch-up
    /// work or leaves multiple deadlines for one viewer and vehicle.
    pub(in crate::udp) fn publish_wrecks(&mut self, now: Instant) {
        if !self.vehicles.has_wrecks() {
            return;
        }
        for (&session, viewer) in &mut self.members {
            if viewer.changes.is_none() {
                continue;
            }
            for _ in 0..viewer.mailbox.tx.capacity().min(4) {
                let (id, full) = if let Some(id) = viewer.pending_wrecks.pop_first() {
                    viewer.wreck_refresh.retain(|(_, other)| other.0 != id);
                    (id, true)
                } else {
                    let Some((_, id)) = viewer.wreck_refresh.pop_front_if(|(at, _)| *at <= now)
                    else {
                        break;
                    };
                    (id.0, false)
                };
                let (Some(vehicle), Some(state)) = (self.vehicles.get(id), self.vehicles.wreck(id))
                else {
                    continue;
                };
                let [x, y, _] = vehicle.position();
                if !self.index.contains_point(session, [x, y]) {
                    continue;
                }
                let model = match vehicle.model() {
                    "SUVBurnt" => Model::Suv,
                    "PickupSpecialBurnt" => Model::PickupSpecial,
                    "PickUpVanBurnt" => Model::PickupVan,
                    "CarNormalBurnt" => Model::CarNormal,
                    name => {
                        tracing::error!(vehicle_id = id, name, "unsupported restored wreck");
                        viewer.changes = None;
                        break;
                    }
                };
                let wreck = Wreck {
                    id: VehicleId(id),
                    model,
                    position: [x, y],
                    rotation: state.rotation,
                    color: state.color,
                    key_id: state.key_id,
                    mechanical_id: state.mechanical_id,
                };
                let packet: Result<super::Body, _> = if full {
                    wreck.encode().map(Into::into)
                } else {
                    empty_passengers(wreck.id, wreck.position).map(Into::into)
                };
                match packet {
                    Ok(body) => {
                        if !viewer.mailbox.inventory(body, 0) {
                            viewer.changes = None;
                            break;
                        }
                        if viewer.wreck_refresh.len() < 512 {
                            viewer
                                .wreck_refresh
                                .push_back((now + Duration::from_secs(1), wreck.id));
                        } else {
                            tracing::trace!(vehicle_id = id, "skipped excess wreck refresh");
                        }
                    }
                    Err(error) => {
                        tracing::error!(vehicle_id=id, %error, "cannot publish saved wreck");
                        viewer.changes = None;
                        break;
                    }
                }
            }
        }
    }
}
