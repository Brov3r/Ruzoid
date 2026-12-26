//! Session-scoped disclosure and durable moves for stationary map containers.
//!
//! A client can name an existing slot but cannot create objects or seed loot.
//! The tick keeps one shared initial ID 125 and ordered per-child changes.

use super::*;
use crate::profiles::Stationary;
use protocol::objects::requested_container;
use world::furniture::{Address, State};

/// One client query that arrived before the corresponding movement report.
pub(super) struct Interest {
    /// Exact requested compartment, including floor and both indices.
    key: StationKey,
    /// Map identity and revision at receipt, invalidated on a furniture move.
    binding: State,
    /// Monotonic deadline that a duplicate cannot extend.
    expires: Instant,
}

/// Resolves the stationary fields of a validated protocol or storage `target`.
///
/// # Errors
///
/// Rejects other endpoint kinds and floors outside a signed byte.
pub(super) fn key(target: Container) -> Result<StationKey, Error> {
    let Container::Object {
        square: [x, y, z],
        object,
        index,
    } = target
    else {
        return Err(Error::Field);
    };
    Ok(StationKey {
        square: Square {
            x,
            y,
            z: i8::try_from(z).map_err(|_| Error::Field)?,
        },
        object,
        index,
    })
}

/// A durable slot with a cached first disclosure and live recipient generations.
pub(super) struct Station {
    /// Revision approved for this view, absent for operator-defined extensions.
    pub(super) binding: Option<State>,
    /// Ordered direct children and instance budget from startup or the last commit.
    pub(super) state: Arc<Stationary>,
    /// Complete initial ID 125 including the zero-group case.
    snapshot: Body,
    /// Sessions which have passed policy and received or queued a snapshot.
    pub(super) viewers: HashSet<SessionId>,
}

/// One storage move with a server-resolved target.
#[derive(Clone, Copy)]
pub(super) struct Route {
    /// Exact slot already disclosed to this session.
    pub(super) key: StationKey,
    /// True when the object receives the instance.
    pub(super) deposit: bool,
    /// Present when the opposite endpoint bypasses the actor's root inventory.
    pub(super) direct: Option<StationTransfer>,
    /// Additional direct child for a two-item root transfer.
    pub(super) second: Option<ItemId>,
}

/// Destination of a transfer that starts in stationary storage.
#[derive(Clone, Copy)]
pub(super) enum Destination {
    /// Another accessible storage compartment.
    Slot(
        /// Current slot address.
        StationKey,
    ),
    /// A drop at an admissible tile.
    Floor(
        /// Target tile.
        Square,
    ),
}

/// Resolves the other location for reservation, range checks and policy.
impl Destination {
    /// Returns the tile and floor to reserve.
    pub(super) fn square(self) -> Square {
        match self {
            Self::Slot(key) => key.square,
            Self::Floor(square) => square,
        }
    }

    /// Returns the immutable endpoint passed to event handlers.
    pub(super) fn location(self) -> Location {
        match self {
            Self::Slot(key) => Location::Stationary(key),
            Self::Floor(square) => Location::Floor(square),
        }
    }
}

/// One additional map endpoint belonging to the same atomic transaction.
pub(super) enum WorldChange {
    /// A floor item consumed by the slot.
    Lift(
        /// Reserved source.
        Lift,
    ),
    /// The withdrawn instance goes directly to the destination slot.
    Slot(
        /// Destination change without a further peer.
        Box<Change>,
    ),
    /// The withdrawn instance becomes one loose item.
    Drop(
        /// Authoritative new placement.
        Arc<FloorDrop>,
    ),
}

/// Validated snapshots prepared before the database transaction.
pub(super) struct Change {
    /// An additional public change when the player carries no part of the transfer.
    pub(super) peer: Option<WorldChange>,
    /// Immutable target shared by policy, range checks and publication.
    pub(super) key: StationKey,
    /// Exact precondition checked by the worker.
    pub(super) source: Arc<Stationary>,
    /// Complete instance transferred with any descendants.
    pub(super) moved: Clothing,
    /// Second validated child and delta for a single two-entry operation.
    pub(super) second: Option<Box<Child>>,
    /// Candidate slot installed only after commit.
    next: Arc<Stationary>,
    /// Encoded replacement for future disclosures.
    snapshot: Body,
    /// One public addition or removal with no private inventory data.
    pub(super) update: BagChange,
}

/// One child and the corresponding public delta in transaction order.
pub(super) struct Child {
    /// Complete authoritative instance.
    pub(super) moved: Clothing,
    /// Removal or addition visible to every authorized viewer.
    update: BagChange,
}

/// Invariants of a staged map transfer.
impl Change {
    /// Returns the second stationary snapshot when a child changes slots.
    pub(super) fn destination(&self) -> Option<&Self> {
        match &self.peer {
            Some(WorldChange::Slot(other)) => Some(other),
            _ => None,
        }
    }

    /// Returns the second tile for locking and end-of-action range checks.
    pub(super) fn other_square(&self) -> Option<Square> {
        Some(match self.peer.as_ref()? {
            WorldChange::Slot(other) => other.key.square,
            WorldChange::Lift(lift) => lift.source.square,
            WorldChange::Drop(row) => row.square,
        })
    }

    /// Rechecks both snapshots, intervening `map` edges and floor visibility before submission.
    pub(super) fn current(
        &self,
        stations: &HashMap<StationKey, Station>,
        session: SessionId,
        actor: &Presence,
        map: &windows::Changes,
    ) -> bool {
        if let Some(second) = &self.second {
            let Some((_, inventory)) = &actor.inventory else {
                return false;
            };
            for item in [&self.moved, &second.moved] {
                let id = item.id();
                if self.update.deposit {
                    if inventory.held(id)
                        || inventory.worn(id)
                        || inventory
                            .get(id)
                            .is_none_or(|v| v.record() != item.record())
                    {
                        return false;
                    }
                } else if inventory.ids().any(|current| current == id) {
                    return false;
                }
            }
        }
        self.other_square()
            .is_none_or(|s| reachable(map, actor.position, s))
            && (!matches!(self.peer, Some(WorldChange::Lift(_)))
                || actor.known_items.contains(&self.moved.id()))
            && std::iter::once(self).chain(self.destination()).all(|edit| {
                stations.get(&edit.key).is_some_and(|slot| {
                    slot.viewers.contains(&session) && Arc::ptr_eq(&slot.state, &edit.source)
                })
            })
    }
}

/// Builds an ID 125 from `items` in server insertion order for `target`.
///
/// # Errors
///
/// Rejects repeated identities, invalid framing or a snapshot exceeding 16 KiB.
fn additions(target: Container, items: &[Clothing]) -> Result<Body, Error> {
    let groups = items
        .iter()
        .map(|item| Group {
            item: item.item(),
            second: None,
        })
        .collect();
    encode(Packet::Add { target, groups })
}

/// Shared validation and snapshot preparation for every slot operation.
impl Store {
    /// Stages a direct child removal or an insertion using `incoming`.
    ///
    /// The caller checks reach and reserves `key`. Only the current viewer
    /// `session` can move `item`. Returns a new snapshot and its public delta.
    ///
    /// # Errors
    ///
    /// Rejects a stale view, wrong child, overfull slot or oversized message.
    pub(super) fn station_change(
        &self,
        session: SessionId,
        key: StationKey,
        item: ItemId,
        incoming: Option<Clothing>,
    ) -> Result<Change, Error> {
        let station = self.stations.get(&key).ok_or(Error::Index)?;
        if station.binding != self.binding(key)
            || !station.viewers.contains(&session)
            || self
                .missed
                .get(&session)
                .is_some_and(|slots| slots.contains_key(&key))
        {
            return Err(Error::Index);
        }
        let mut candidate = (*station.state).clone();
        let Child { moved, update } = Child::stage(&mut candidate, key, item, incoming)?;
        let snapshot = additions(target(key), &candidate.contents)?;
        Ok(Change {
            peer: None,
            key,
            source: station.state.clone(),
            moved,
            second: None,
            next: Arc::new(candidate),
            snapshot,
            update,
        })
    }
}

/// Shared child validation for single moves and both entries of a pair.
impl Child {
    /// Inserts `incoming` or removes `item` from the private `candidate` at `key`.
    ///
    /// # Errors
    ///
    /// Discard the candidate on a missing or repeated identity, a capacity
    /// violation or an encoding failure.
    fn stage(
        candidate: &mut Stationary,
        key: StationKey,
        item: ItemId,
        incoming: Option<Clothing>,
    ) -> Result<Self, Error> {
        let deposit = incoming.is_some();
        let moved = if let Some(moved) = incoming {
            if item != moved.id() || !candidate.accepts(&moved) {
                return Err(Error::Index);
            }
            let mut ids = HashSet::with_capacity(usize::from(candidate.capacity));
            for id in candidate
                .contents
                .iter()
                .chain([&moved])
                .flat_map(Clothing::ids)
            {
                if !ids.insert(id) || ids.len() > usize::from(candidate.capacity) {
                    return Err(Error::Length);
                }
            }
            candidate.contents.push(moved.clone());
            moved
        } else {
            let index = candidate
                .contents
                .iter()
                .position(|v| v.id() == item)
                .ok_or(Error::Index)?;
            candidate.contents.remove(index)
        };
        let wire = target(key);
        let body = if deposit {
            additions(wire, std::slice::from_ref(&moved))?
        } else {
            encode(Packet::Remove { target: wire, item })?
        };
        Ok(Self {
            moved,
            update: BagChange {
                item,
                deposit,
                body,
            },
        })
    }
}

/// Staging of one storage transfer without changing committed state.
impl Proposal {
    /// Resolves the initial duration from authoritative `inventory` or `store` records.
    ///
    /// A pair uses the maximum effective weight of the two identical items,
    /// limited to three units. Single actions keep their existing timing rules.
    ///
    /// # Errors
    ///
    /// Rejects undisclosed slots, absent children and mismatched or unsupported types.
    pub(super) fn initial_duration(
        &self,
        inventory: &Inventory,
        store: &Store,
    ) -> Result<Duration, Error> {
        if let Operation::Cargo(request) = self.kind {
            return store.cargo_duration(inventory, request);
        }
        let Action::MovePair {
            items: [first, second],
            key,
            deposit,
            ..
        } = self.event.action
        else {
            return Ok(self.kind.duration());
        };
        let slot = store
            .stations
            .get(&key)
            .filter(|slot| slot.viewers.contains(&self.event.session))
            .ok_or(Error::Index)?;
        let item = |id| {
            if deposit {
                inventory.get(id)
            } else {
                slot.state.contents.iter().find(|v| v.id() == id)
            }
            .ok_or(Error::Index)
        };
        let weight = item(first)?
            .plain_pair_weight_milli(item(second)?)
            .ok_or(Error::Field)?;
        Ok(Duration::from_millis(u64::from(weight.clamp(10, 3000))))
    }

    /// Builds the acceptance and candidate change for `route`.
    ///
    /// Only carried routes modify `next`. World sources stage any shifted
    /// suffix in `placements`. Append both changes and completion to `replies`.
    /// The validated duration `millis` is shared by acceptance and completion.
    ///
    /// # Errors
    ///
    /// Rejects missing or stale views in `store`, invalid ownership, capacity
    /// or encoding. The caller discards the private staging buffers on failure.
    pub(super) fn stationary(
        &self,
        store: &Store,
        route: Route,
        next: &mut Inventory,
        millis: i64,
        replies: &mut Vec<Body>,
        placements: &mut Vec<Placed>,
    ) -> Result<(Body, Change), Error> {
        let Route {
            key,
            deposit,
            direct,
            second,
        } = route;
        if let Some(second) = second {
            return self.station_pair(store, route, next, second, millis, replies);
        }
        let session = self.event.session;
        let item = self.item;
        let peer = direct.map(StationTransfer::peer);
        let mut floor = None;
        let incoming = if deposit {
            let moved = match peer {
                Some(StationPeer::Bag(request)) => next.take_from_bag(request.bag, item)?,
                Some(StationPeer::Floor(request)) => {
                    if !store
                        .viewers
                        .get(&item)
                        .is_some_and(|viewers| viewers.contains(&session))
                        || store.deferred.contains_key(&(item, session))
                    {
                        return Err(Error::Index);
                    }
                    let (placed, lift) = store.lift(request, placements)?;
                    floor = Some(lift);
                    placed.garment.clone()
                }
                None => next.take(item)?,
            };
            Some(moved)
        } else {
            None
        };
        let mut edit = store.station_change(session, key, item, incoming)?;
        if !deposit {
            if let Some(StationPeer::Bag(request)) = peer {
                next.insert_into_bag(request.bag, edit.moved.clone())?;
            } else {
                next.insert(edit.moved.clone())?;
            }
        }
        let wire = target(key);
        let actor = Actor::Online(self.id);
        let inventory = Container::Inventory(actor);
        let (from, to) = if deposit {
            (inventory, wire)
        } else {
            (wire, inventory)
        };
        let status = |phase| {
            if let Some(request) = direct {
                return request.reply(self.id, phase).map(Body::from);
            }
            encode(Packet::Transfer {
                action: self.reference,
                actor,
                phase,
                item,
                from,
                to,
            })
        };
        let other = match (peer, deposit) {
            (Some(StationPeer::Bag(bag)), true) => bag.removal(self.id)?.into(),
            (Some(StationPeer::Floor(_)), true) => {
                floor.as_ref().ok_or(Error::Field)?.removal.clone()
            }
            (Some(StationPeer::Bag(bag)), false) => bag
                .addition(self.id, edit.moved.item())
                .map_err(|_| Error::Field)?
                .into(),
            (_, true) => encode(Packet::Remove { target: from, item })?,
            (_, false) => additions(to, std::slice::from_ref(&edit.moved))?,
        };
        edit.peer = floor.map(WorldChange::Lift);
        let delta = edit.update.body.clone();
        replies.extend(if deposit {
            [other, delta]
        } else {
            [delta, other]
        });
        replies.push(status(Phase::Done(millis))?);
        Ok((status(Phase::Accepted(millis))?, edit))
    }

    /// Stages both simple items under one reservation and one pair of status messages.
    ///
    /// Validates the shared `route` in `store`, then applies the first and
    /// `second` child to the same candidate slot and private inventory `next`.
    /// The acceptance and final status in `replies` share `millis`.
    ///
    /// # Errors
    ///
    /// Discard staging on unsupported custody, insufficient room, a missing
    /// child, a mixed selection or an unencodable result.
    fn station_pair(
        &self,
        store: &Store,
        route: Route,
        next: &mut Inventory,
        second: ItemId,
        millis: i64,
        replies: &mut Vec<Body>,
    ) -> Result<(Body, Change), Error> {
        let Route { key, deposit, .. } = route;
        let items = [self.item, second];
        if route.direct.is_some() || items.iter().any(|&id| next.held(id) || next.worn(id)) {
            return Err(Error::Field);
        }
        let first = deposit.then(|| next.take(self.item)).transpose()?;
        let mut edit = store.station_change(self.event.session, key, self.item, first)?;
        let incoming = deposit.then(|| next.take(second)).transpose()?;
        let candidate = Arc::make_mut(&mut edit.next);
        let child = Child::stage(candidate, key, second, incoming)?;
        let slot = target(key);
        edit.snapshot = additions(slot, &candidate.contents)?;
        let actor = Actor::Online(self.id);
        let root = Container::Inventory(actor);
        if edit.moved.plain_pair_weight_milli(&child.moved).is_none() {
            return Err(Error::Field);
        }
        for (moved, update) in [(&edit.moved, &edit.update), (&child.moved, &child.update)] {
            if deposit {
                replies.push(encode(Packet::Remove {
                    target: root,
                    item: moved.id(),
                })?);
                replies.push(update.body.clone());
            } else {
                next.insert(moved.clone())?;
                replies.push(update.body.clone());
                replies.push(additions(root, std::slice::from_ref(moved))?);
            }
        }
        edit.second = Some(Box::new(child));
        let status = |phase| {
            StationPair {
                action: self.reference,
                actor,
                items,
                target: slot,
                deposit,
                phase,
            }
            .encode()
            .map(Body::from)
            .map_err(|_| Error::Field)
        };
        replies.push(status(Phase::Done(millis))?);
        Ok((status(Phase::Accepted(millis))?, edit))
    }
}

/// Publication and lifetime of stationary object views on the tick owner.
impl Hub {
    /// Registers `slots` from the active reset before the first admission.
    ///
    /// # Errors
    ///
    /// Rejects duplicates, unencodable snapshots or a collision with persisted
    /// floor slots. On error the caller discards the unpublished hub.
    pub(in crate::udp) fn restore_stations(&mut self, slots: Vec<Stationary>) -> Result<(), Error> {
        for slot in slots {
            let key = key(slot.target)?;
            if self.items.stations.contains_key(&key)
                || self.items.square(key.square).next().is_some()
            {
                return Err(Error::Index);
            }
            let snapshot = additions(slot.target, &slot.contents)?;
            self.items.occupied.insert(key.square);
            self.items.stations.insert(
                key,
                Station {
                    binding: None,
                    state: Arc::new(slot),
                    snapshot,
                    viewers: HashSet::new(),
                },
            );
        }
        Ok(())
    }

    /// Authorizes the first contents request `body` from generation `session`.
    ///
    /// # Errors
    ///
    /// Rejects foreign slots, absent objects, stale membership, distant requests
    /// and queue pressure. An allowed duplicate sends nothing.
    pub(in crate::udp::replication) fn disclose(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let key = key(requested_container(body)?)?;
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        if reachable(&self.windows, actor.position, key.square) {
            if let Some(queue) = self.items.approaching.get_mut(&session) {
                queue.retain(|entry| entry.key != key);
            }
            return self.open_station(session, key);
        }
        let [x, y, z] = actor.position.map(f32::floor);
        let target = key.square;
        if actor.inventory.is_none()
            || z != f32::from(target.z)
            || (x - f32::from(u16::try_from(target.x).map_err(|_| Error::Index)?)).abs() > 2.0
            || (y - f32::from(u16::try_from(target.y).map_err(|_| Error::Index)?)).abs() > 2.0
        {
            return Err(Error::Index);
        }
        let binding = self.items.binding(key).ok_or(Error::Index)?;
        let now = Instant::now();
        let queue = self.items.approaching.entry(session).or_default();
        queue.retain(|entry| entry.expires > now);
        if queue.iter().any(|entry| entry.key == key) {
            return Ok(());
        }
        if queue.len() >= 8 {
            return Err(Error::Length);
        }
        queue.push(Interest {
            key,
            binding,
            expires: now + Duration::from_secs(1),
        });
        tracing::trace!(
            client_id = session.0,
            ?key,
            ?x,
            ?y,
            "container query awaiting movement"
        );
        Ok(())
    }

    /// Requests one disclosure for `session` and the active object `key`.
    ///
    /// # Errors
    ///
    /// Rejects stale or unreachable views, invalid addresses and bounded queue overflow.
    pub(super) fn open_station(
        &mut self,
        session: SessionId,
        key: StationKey,
    ) -> Result<(), Error> {
        if self
            .items
            .pending
            .values()
            .any(|v| matches!(&v.transfer,Some(Transfer::Carton(edit)) if edit.square==key.square))
        {
            return Err(Error::Index);
        }
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        if actor.inventory.is_none() || !reachable(&self.windows, actor.position, key.square) {
            return Err(Error::Index);
        }
        let binding = self.items.binding(key);
        let cached = self.items.stations.get(&key);
        let pending = self.items.opening.get(&key);
        if cached.is_some_and(|v| v.binding != binding)
            || pending.is_some_and(|v| Some(v.binding) != binding)
        {
            return Err(Error::Index);
        }
        if cached.is_some_and(|v| v.viewers.contains(&session))
            || pending.is_some_and(|v| v.waiters.contains(&session))
        {
            return Ok(());
        }
        if cached.is_none() && (binding.is_none() || self.items.square(key.square).next().is_some())
        {
            return Err(Error::Index);
        }
        if cached.is_none()
            && ((pending.is_none() && self.items.opening.len() >= 64)
                || self
                    .items
                    .opening
                    .values()
                    .filter(|v| v.waiters.contains(&session))
                    .count()
                    >= 8)
        {
            return Err(Error::Length);
        }
        if !self.events.permits(disclosure(session, key), Edit::None) {
            return Ok(());
        }
        if cached.is_some() {
            return self.deliver_station(session, key);
        }
        let binding = binding.ok_or(Error::Index)?;
        self.items
            .opening
            .entry(key)
            .or_insert_with(|| Opening {
                binding,
                waiters: Vec::new(),
                result: None,
            })
            .waiters
            .push(session);
        Ok(())
    }

    /// Sends one committed snapshot for a previously approved disclosure.
    ///
    /// # Errors
    ///
    /// Rejects expired generations, lost range, absent data or mailbox pressure.
    fn deliver_station(&mut self, session: SessionId, key: StationKey) -> Result<(), Error> {
        let result = (|| {
            let actor = self.members.get(&session).ok_or(Error::Index)?;
            if actor.inventory.is_none() || !reachable(&self.windows, actor.position, key.square) {
                return Err(Error::Index);
            }
            // Keep nearby subscriptions and their ordered deltas intact.
            let evict = if let Some(visits) = self.items.visits.get(&session)
                && visits.len() >= 64
            {
                Some(
                    *visits
                        .iter()
                        .find(|old| !reachable(&self.windows, actor.position, old.square))
                        .ok_or(Error::Length)?,
                )
            } else {
                None
            };
            let label = self.items.carton_label(key)?;
            let station = self.items.stations.get_mut(&key).ok_or(Error::Index)?;
            // Preserve ordering behind any queued object introductions.
            if label.is_some() || self.items.loading.contains_key(&session) {
                let queue = self.items.loading.entry(session).or_default();
                if queue.len() + usize::from(label.is_some()) >= MAX_WORLD_DROPS {
                    return Err(Error::Length);
                }
                queue.push_back(station.snapshot.clone());
                queue.extend(label);
            } else if !actor.mailbox.inventory(station.snapshot.clone(), 1) {
                return Err(Error::Length);
            }
            station.viewers.insert(session);
            if let Some(body) = station.overlay(key, None) {
                send_overlay(actor, body);
            }
            tracing::trace!(
                client_id = session.0,
                ?key,
                roots = station.state.contents.len(),
                "disclosed stationary container"
            );
            let visits = self.items.visits.entry(session).or_default();
            visits.push_back(key);
            if let Some(old) = evict {
                visits.retain(|v| *v != old);
                if let Some(queue) = self.items.missed.get_mut(&session) {
                    queue.remove(&old);
                }
                self.items.unsubscribe(session, old);
            }
            Ok(())
        })();
        let event = disclosure(session, key);
        self.events.emit(if result.is_ok() {
            Notice::Applied(event)
        } else {
            Notice::Rejected(event)
        });
        result
    }

    /// Invalidates all views and pending disclosures for a departing generation.
    pub(super) fn release_stations(&mut self, session: SessionId) {
        self.items.approaching.remove(&session);
        if let Some(visits) = self.items.visits.remove(&session) {
            for key in visits {
                self.items.unsubscribe(session, key);
            }
        }
        self.items.opening.retain(|&key, v| {
            if let Some(i) = v.waiters.iter().position(|v| *v == session) {
                v.waiters.swap_remove(i);
                self.events
                    .emit(Notice::Cancelled(disclosure(session, key)));
            }
            v.result.is_some() || !v.waiters.is_empty()
        });
    }

    /// Hands cold requests to the SQLite owner and polls earlier replies.
    ///
    /// Saturation leaves a bounded request pending without repeating policy.
    pub(super) fn load_stations(&mut self, jobs: &mpsc::Sender<Work>, reset: i32) {
        let mut finished = Vec::new();
        for (&key, opening) in &mut self.items.opening {
            if let Some(rx) = &mut opening.result {
                match rx.try_recv() {
                    Ok(state) => finished.push((key, state)),
                    Err(oneshot::error::TryRecvError::Empty) => {}
                    Err(oneshot::error::TryRecvError::Closed) => finished.push((key, None)),
                }
                continue;
            }
            opening.waiters.retain(|&session| {
                if self.members.get(&session).is_some_and(|m| {
                    m.inventory.is_some() && reachable(&self.windows, m.position, key.square)
                }) {
                    return true;
                }
                self.events.emit(Notice::Rejected(disclosure(session, key)));
                false
            });
            if opening.waiters.is_empty() {
                finished.push((key, None));
                continue;
            }
            match jobs.try_reserve() {
                Ok(permit) => {
                    let (reply, rx) = oneshot::channel();
                    permit.send(Work::Explore(Explore {
                        key,
                        binding: opening.binding,
                        reset,
                        reply,
                    }));
                    opening.result = Some(rx);
                }
                Err(mpsc::error::TrySendError::Full(_)) => {}
                Err(mpsc::error::TrySendError::Closed(_)) => finished.push((key, None)),
            }
        }
        for (address, state) in finished {
            let Some(opening) = self.items.opening.remove(&address) else {
                continue;
            };
            if opening.waiters.is_empty() {
                continue;
            }
            let station = state.and_then(|state| {
                if self.items.binding(address) != Some(opening.binding)
                    || state.target != original(opening.binding, address.index)
                {
                    return None;
                }
                match additions(target(address), &state.contents) {
                    Ok(snapshot) => Some(Station {
                        binding: Some(opening.binding),
                        state: Arc::new(state),
                        snapshot,
                        viewers: HashSet::new(),
                    }),
                    Err(error) => {
                        tracing::error!(?address, ?error, "invalid stored container snapshot");
                        None
                    }
                }
            });
            if let Some(station) = station {
                self.items.stations.insert(address, station);
            }
            for session in opening.waiters {
                if let Err(error) = self.deliver_station(session, address) {
                    tracing::debug!(
                        client_id = session.0,
                        ?address,
                        ?error,
                        "container disclosure rejected"
                    );
                }
            }
            self.items.unload_station(address);
        }
    }

    /// Cancels pending disclosures on shutdown, waiting only for submitted writes.
    pub(super) async fn drain_stations(&mut self) {
        for (key, opening) in self.items.opening.drain() {
            for session in opening.waiters {
                self.events
                    .emit(Notice::Cancelled(disclosure(session, key)));
            }
            if let Some(rx) = opening.result
                && rx.await.is_err()
            {
                tracing::error!(?key, "database worker lost during container initialization");
            }
        }
    }

    /// Schedules missed changes once `session` is back within interaction range.
    pub(in crate::udp::replication) fn revisit_stations(&mut self, session: SessionId) {
        let Some(changes) = self.items.missed.get_mut(&session) else {
            return;
        };
        let Some(member) = self.members.get_mut(&session) else {
            return;
        };
        changes.retain(|key, updates| {
            if !reachable(&self.windows, member.position, key.square) {
                return true;
            }
            for update in updates.drain(..) {
                Store::enqueue(&mut self.items.loading, session, member, update.body);
            }
            if let Some(body) = self
                .items
                .stations
                .get(key)
                .and_then(|slot| slot.overlay(*key, None))
            {
                send_overlay(member, body);
            }
            false
        });
        if changes.is_empty() {
            self.items.missed.remove(&session);
        }
    }

    /// Rechecks pending interest at simulation time `now` for the moving `session`.
    pub(super) fn approach(&mut self, session: SessionId, now: Instant) {
        if let Some(position) = self.members.get(&session).map(|actor| actor.position)
            && let Some(mut pending) = self.items.approaching.remove(&session)
        {
            pending.retain(|entry| {
                let key = entry.key;
                if now >= entry.expires || position[2].floor() != f32::from(key.square.z) {
                    return false;
                }
                if !reachable(&self.windows, position, key.square) {
                    return true;
                }
                if self.items.binding(key) == Some(entry.binding)
                    && let Err(error) = self.open_station(session, key)
                {
                    tracing::debug!(
                        client_id = session.0,
                        ?key,
                        ?error,
                        "deferred container query rejected"
                    );
                }
                false
            });
            if !pending.is_empty() {
                self.items.approaching.insert(session, pending);
            }
        }
    }

    /// Publishes `edit` after commit, omitting the private replies of `session`.
    pub(super) fn publish_stationary(&mut self, session: SessionId, edit: &Change) {
        let Some(station) = self.items.stations.get_mut(&edit.key) else {
            tracing::error!(client_id=session.0, key=?edit.key, "reserved stationary container missing after commit");
            return;
        };
        let previous = station.state.contents.len();
        station.state = edit.next.clone();
        station.snapshot = edit.snapshot.clone();
        let overlay = station.overlay(edit.key, Some(previous));
        for &observer in &station.viewers {
            let Some(member) = self.members.get_mut(&observer) else {
                continue;
            };
            if observer == session {
                if let Some(body) = &overlay
                    && reachable(&self.windows, member.position, edit.key.square)
                {
                    send_overlay(member, body.clone());
                }
                continue;
            }
            let deltas =
                std::iter::once(&edit.update).chain(edit.second.as_ref().map(|v| &v.update));
            if reachable(&self.windows, member.position, edit.key.square) {
                for delta in deltas {
                    Store::enqueue(
                        &mut self.items.loading,
                        observer,
                        member,
                        delta.body.clone(),
                    );
                }
                if let Some(body) = &overlay {
                    send_overlay(member, body.clone());
                }
            } else {
                let missed = self.items.missed.entry(observer).or_default();
                let updates = missed.entry(edit.key).or_default();
                for delta in deltas {
                    delta.defer(updates);
                }
                if updates.is_empty() {
                    missed.remove(&edit.key);
                }
                if missed.is_empty() {
                    self.items.missed.remove(&observer);
                }
            }
        }
    }
}

/// Derives an appearance exclusively from committed primary-slot contents.
impl Station {
    /// Returns the indexed fridge appearance at `key`, skipping unchanged
    /// styles when `previous` supplies the count immediately before a commit.
    fn overlay(&self, key: StationKey, previous: Option<usize>) -> Option<Body> {
        let square = coordinates(key);
        if key.index != 0
            || self.binding?.origin
                != (Address {
                    square,
                    object: key.object,
                })
        {
            return None;
        }
        let style = |count| world::geometry::fridge_overlay(square, key.object, count);
        let name = style(self.state.contents.len())?;
        if previous.and_then(style) == Some(name) {
            return None;
        }
        let object = Object {
            square: key.square,
            index: key.object,
        };
        match (Response::Overlay { object, name }).encode() {
            Ok(body) => Some(body.into()),
            Err(error) => {
                tracing::error!(?error, ?key, "invalid industrial fridge appearance");
                None
            }
        }
    }
}

/// Sends an optional display change after reserving the contents for `viewer`.
fn send_overlay(viewer: &Presence, body: Body) {
    if let Err(error) = viewer.mailbox.private_reply(body) {
        tracing::trace!(?error, "skipped fridge appearance for unavailable viewer");
    }
}

/// Returns the immutable action identity for one view.
fn disclosure(session: SessionId, key: StationKey) -> Event {
    Event {
        session,
        action: Action::ContainerContents(key),
    }
}

/// Resolves the map position of a stationary endpoint.
fn coordinates(key: StationKey) -> [i32; 3] {
    [key.square.x, key.square.y, i32::from(key.square.z)]
}

/// Returns the player-visible endpoint for `key`.
pub(super) fn target(key: StationKey) -> Container {
    Container::Object {
        square: coordinates(key),
        object: key.object,
        index: key.index,
    }
}

/// Resolves the durable endpoint for compartment `index` of `binding`.
fn original(binding: State, index: i16) -> Container {
    Container::Object {
        square: binding.origin.square,
        object: binding.origin.object,
        index,
    }
}

/// Shared cache eviction and revision checks on the tick owner.
impl Store {
    /// Resolves `key` using the active layout before consulting base metadata.
    pub(super) fn binding(&self, key: StationKey) -> Option<State> {
        let state = self.furniture.at(Address {
            square: coordinates(key),
            object: key.object,
        })?;
        if key.index != 0 {
            world::storage::lookup(state.origin.square, state.origin.object, key.index)?;
        }
        Some(state)
    }

    /// Removes the view of generation `session` from slot `key`.
    fn unsubscribe(&mut self, session: SessionId, key: StationKey) {
        if let Some(station) = self.stations.get_mut(&key) {
            station.viewers.remove(&session);
            self.unload_station(key);
        }
    }

    /// Releases an idle mapped snapshot unless a transfer still owns it.
    pub(super) fn unload_station(&mut self, key: StationKey) {
        if self
            .stations
            .get(&key)
            .is_some_and(|v| v.viewers.is_empty() && v.binding.is_some())
            && !self
                .pending
                .values()
                .any(|v| matches!(&v.transfer,Some(Transfer::Stationary(edit)) if edit.key==key || edit.destination().is_some_and(|change|change.key==key)))
        {
            self.stations.remove(&key);
        }
    }
}

/// A single read or first initialization shared across authorized sessions.
pub(super) struct Opening {
    /// Original storage key and expected object revision.
    binding: State,
    /// Unique approved recipient generations, bounded by active membership.
    waiters: Vec<SessionId>,
    /// Present after handoff to the SQLite worker.
    result: Option<oneshot::Receiver<Option<Stationary>>>,
}

/// Database work for a validated map address.
pub(in crate::udp) struct Explore {
    /// Immutable storage identity at the time of approval.
    binding: State,
    /// Server-resolved address.
    key: StationKey,
    /// Active world identity.
    reset: i32,
    /// Completion after commit or rollback.
    reply: oneshot::Sender<Option<Stationary>>,
}

/// Stationary work on the existing single database owner.
impl Explore {
    /// Resolves the slot in `db` with the login dictionary `definitions`.
    ///
    /// Logs failures once and signals a rejected disclosure to the tick.
    pub(in crate::udp) fn run(
        self,
        db: &mut rusqlite::Connection,
        definitions: &protocol::character::Definitions,
    ) {
        let key = self.key;
        let target = original(self.binding, key.index);
        let state = match profiles::discover(db, self.reset, target, definitions) {
            Ok(state) => Some(state),
            Err(error) => {
                tracing::error!(?key,reset_id=self.reset,%error,"failed to resolve stationary container");
                None
            }
        };
        if self.reply.send(state).is_err() {
            tracing::debug!(?key, "container owner stopped before disclosure");
        }
    }
}
