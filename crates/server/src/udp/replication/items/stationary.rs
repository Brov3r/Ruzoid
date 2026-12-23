//! Session-scoped disclosure and durable moves for stationary map containers.
//!
//! A client can name an existing slot but cannot create objects or seed loot.
//! The tick keeps one shared initial ID 125 and ordered per-child changes.

use super::*;
use crate::profiles::Stationary;
use protocol::objects::requested_container;
use world::furniture::{Address, State};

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

/// Validated snapshots prepared before the database transaction.
pub(super) struct Change {
    /// Immutable target shared by policy, range checks and publication.
    pub(super) key: StationKey,
    /// Exact precondition checked by the worker.
    pub(super) source: Arc<Stationary>,
    /// Complete instance transferred with any descendants.
    pub(super) moved: Clothing,
    /// Candidate slot installed only after commit.
    next: Arc<Stationary>,
    /// Encoded replacement for future disclosures.
    snapshot: Body,
    /// One public addition or removal with no private inventory data.
    update: BagChange,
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

/// Staging of one direct root transfer without changing committed state.
impl Proposal {
    /// Builds the acceptance and candidate change for slot `key`.
    ///
    /// A `deposit` takes a root from `next`, otherwise the matching direct child
    /// is inserted. Append the two endpoint changes and completion to `replies`.
    /// The validated duration `millis` is shared by acceptance and completion.
    ///
    /// # Errors
    ///
    /// Rejects missing or stale views in `store`, invalid ownership, capacity
    /// or encoding. The caller discards the private staging buffers on failure.
    pub(super) fn stationary(
        &self,
        store: &Store,
        key: StationKey,
        deposit: bool,
        next: &mut Inventory,
        millis: i64,
        replies: &mut Vec<Body>,
    ) -> Result<(Body, Change), Error> {
        let session = self.event.session;
        let station = store.stations.get(&key).ok_or(Error::Index)?;
        if station.binding != store.binding(key)
            || !station.viewers.contains(&session)
            || store
                .missed
                .get(&session)
                .is_some_and(|slots| slots.contains_key(&key))
        {
            return Err(Error::Index);
        }
        let mut candidate = (*station.state).clone();
        let item = self.item;
        let moved = if deposit {
            let moved = next.take(item)?;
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
            let moved = candidate.contents.remove(index);
            next.insert(moved.clone())?;
            moved
        };
        let wire = target(key);
        let snapshot = additions(wire, &candidate.contents)?;
        let actor = Actor::Online(self.id);
        let inventory = Container::Inventory(actor);
        let (from, to) = if deposit {
            (inventory, wire)
        } else {
            (wire, inventory)
        };
        let status = |phase| {
            encode(Packet::Transfer {
                action: self.reference,
                actor,
                phase,
                item,
                from,
                to,
            })
        };
        let removal = encode(Packet::Remove { target: from, item })?;
        let addition = additions(to, std::slice::from_ref(&moved))?;
        let update = BagChange {
            item,
            deposit,
            body: if deposit {
                addition.clone()
            } else {
                removal.clone()
            },
        };
        replies.extend([removal, addition, status(Phase::Done(millis))?]);
        Ok((
            status(Phase::Accepted(millis))?,
            Change {
                key,
                source: station.state.clone(),
                moved,
                next: Arc::new(candidate),
                snapshot,
                update,
            },
        ))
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
        self.open_station(session, key(requested_container(body)?)?)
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
        if actor.inventory.is_none() || !reachable(actor.position, key.square) {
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
            if actor.inventory.is_none() || !reachable(actor.position, key.square) {
                return Err(Error::Index);
            }
            // Keep nearby subscriptions and their ordered deltas intact.
            let evict = if let Some(visits) = self.items.visits.get(&session)
                && visits.len() >= 64
            {
                Some(
                    *visits
                        .iter()
                        .find(|old| !reachable(actor.position, old.square))
                        .ok_or(Error::Length)?,
                )
            } else {
                None
            };
            let station = self.items.stations.get_mut(&key).ok_or(Error::Index)?;
            // Preserve ordering behind any queued object introductions.
            if let Some(queue) = self.items.loading.get_mut(&session) {
                if queue.len() >= MAX_WORLD_DROPS {
                    return Err(Error::Length);
                }
                queue.push_back(station.snapshot.clone());
            } else if !actor.mailbox.inventory(station.snapshot.clone(), 1) {
                return Err(Error::Length);
            }
            station.viewers.insert(session);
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
                if self
                    .members
                    .get(&session)
                    .is_some_and(|m| m.inventory.is_some() && reachable(m.position, key.square))
                {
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
            if !reachable(member.position, key.square) {
                return true;
            }
            for update in updates.drain(..) {
                Store::enqueue(&mut self.items.loading, session, member, update.body);
            }
            false
        });
        if changes.is_empty() {
            self.items.missed.remove(&session);
        }
    }

    /// Publishes `edit` after commit, omitting the private replies of `session`.
    pub(super) fn publish_stationary(&mut self, session: SessionId, edit: &Change) {
        let Some(station) = self.items.stations.get_mut(&edit.key) else {
            tracing::error!(client_id=session.0, key=?edit.key, "reserved stationary container missing after commit");
            return;
        };
        station.state = edit.next.clone();
        station.snapshot = edit.snapshot.clone();
        for &observer in &station.viewers {
            if observer == session {
                continue;
            }
            let Some(member) = self.members.get_mut(&observer) else {
                continue;
            };
            if reachable(member.position, edit.key.square) {
                Store::enqueue(
                    &mut self.items.loading,
                    observer,
                    member,
                    edit.update.body.clone(),
                );
            } else {
                let missed = self.items.missed.entry(observer).or_default();
                let updates = missed.entry(edit.key).or_default();
                edit.update.defer(updates);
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
fn target(key: StationKey) -> Container {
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
    fn binding(&self, key: StationKey) -> Option<State> {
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
                .any(|v| matches!(&v.transfer,Some(Transfer::Stationary(edit)) if edit.key==key))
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
