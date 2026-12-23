//! Timed transitions between single-tile storage furniture and a root inventory item.
//!
//! The actor supplies an intent. Only the authoritative map and owned inventory
//! can establish a sprite, origin and current location. A return to the original
//! tile keeps the same explored stationary row and monotonically advances its version.

use super::*;
use protocol::{
    character::Definitions,
    equipment::{Furniture, FurnitureMode},
    objects::{
        SpriteId,
        furniture::{Placement, box_key, chest_face},
    },
};
use world::furniture::{Address, Layout, Location as Position, Package, State, sprite};

/// Current changes to vanilla floor tiles, grouped by the eight-tile chunk.
#[derive(Default)]
pub(super) struct Changes {
    /// World dictionary shared with login and the storage worker.
    definitions: Option<Arc<Definitions>>,
    /// Each square has at most one difference relative to its original image.
    chunks: HashMap<[i32; 2], HashMap<Square, Body>>,
}

/// Two immutable versions compared by the worker and delivered after commit.
pub(super) struct Change {
    /// Current authoritative object before pickup or installation.
    pub(super) before: State,
    /// Expected revision following the transaction.
    pub(super) after: State,
    /// Reserved tile for the operation.
    pub(super) square: Square,
    /// Positive inventory identity created or consumed by the action.
    pub(super) item: ItemId,
    /// A single removal or placement shared by observers.
    update: Body,
}

/// Converts `address` to the protocol tile without narrowing the floor silently.
///
/// # Errors
///
/// Rejects floors outside the signed byte range.
fn tile(address: Address) -> Result<Square, Error> {
    let [x, y, z] = address.square;
    Ok(Square {
        x,
        y,
        z: i8::try_from(z).map_err(|_| Error::Field)?,
    })
}

/// Constructs the observer update for `square` with the known `origin` sprite.
///
/// # Errors
///
/// Rejects missing metadata or invalid object addresses. Only standalone
/// containers at index one above the floor can reach this path.
fn notification(origin: Address, square: Square, pickup: bool) -> Result<Body, Error> {
    let object = Object { square, index: 1 };
    if pickup {
        return Ok(Response::RemoveItem(object).encode()?.into());
    }
    Ok(Placement {
        object,
        sprite: SpriteId(sprite(origin).ok_or(Error::Field)?),
        looted: false,
    }
    .encode_moved_carton()?
    .into())
}

/// Creates a positive candidate identity for a server-issued furniture item.
///
/// The worker reserves it in the same transaction as the character. A collision
/// fails the operation before the new item can be announced.
fn instance() -> Result<ItemId, Error> {
    use std::hash::{BuildHasher, RandomState};
    let number = RandomState::new().hash_one(()) % 2_147_483_647 + 1;
    Ok(ItemId(i32::try_from(number).map_err(|_| Error::Field)?))
}

/// Checks whether an admitted player occupies the proposed placement tile.
///
/// Uses the spatial `index` to resolve nearby `members`. Invalid coordinates
/// and stale spatial entries make `square` unavailable.
pub(super) fn blocked(
    index: &world::visibility::Index,
    members: &HashMap<SessionId, Presence>,
    square: Square,
) -> bool {
    let (Ok(x), Ok(y)) = (u16::try_from(square.x), u16::try_from(square.y)) else {
        return true;
    };
    let position = [f32::from(x), f32::from(y), f32::from(square.z)];
    index.observers_at([x, y]).any(|id| {
        members
            .get(&id)
            .is_none_or(|m| m.position.map(f32::floor) == position)
    })
}

/// Per-square differences against the built-in map.
impl Changes {
    /// Publishes `body` for `square` or clears it when `base` was restored.
    fn update(&mut self, square: Square, base: bool, body: Body) {
        let key = chunk(square);
        if base {
            if let Some(rows) = self.chunks.get_mut(&key) {
                rows.remove(&square);
                if rows.is_empty() {
                    self.chunks.remove(&key);
                }
            }
        } else {
            self.chunks.entry(key).or_default().insert(square, body);
        }
    }
}

/// Staging, rollback and visibility for eligible storage furniture.
impl Hub {
    /// Installs validated `layout` and shared `definitions` before first admission.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent addresses or unsupported object encodings.
    pub(in crate::udp) fn restore_cartons(
        &mut self,
        layout: Layout,
        definitions: Arc<Definitions>,
    ) -> Result<(), Error> {
        let mut changes = Changes {
            definitions: Some(definitions),
            ..Default::default()
        };
        for state in layout.changes() {
            if state.location == Position::Placed(state.origin) {
                continue;
            }
            let origin = tile(state.origin)?;
            changes.update(origin, false, notification(state.origin, origin, true)?);
            if let Position::Placed(address) = state.location {
                let destination = tile(address)?;
                changes.update(
                    destination,
                    false,
                    notification(state.origin, destination, false)?,
                );
            }
        }
        self.items.cartons = changes;
        self.items.furniture = layout;
        Ok(())
    }

    /// Sends map changes for the newly entered chunk window of `session`.
    ///
    /// The previous `old` position is absent on entry. Repeated state queries
    /// alone never replay an index-based removal against the same square.
    pub(super) fn visible_cartons(&mut self, session: SessionId, old: Option<[f32; 3]>) {
        if self.items.cartons.chunks.is_empty() {
            return;
        }
        let Some(member) = self.members.get_mut(&session) else {
            return;
        };
        let [cx, cy] = floor_center(member.position);
        let previous = old.map(floor_center);
        let radius = i32::from((member.width / 2).min(6));
        if previous != Some([cx, cy]) {
            for x in cx - radius..=cx + radius {
                for y in cy - radius..=cy + radius {
                    if previous.is_some_and(|[px, py]| {
                        (px - x).abs() <= radius && (py - y).abs() <= radius
                    }) {
                        continue;
                    }
                    if let Some(rows) = self.items.cartons.chunks.get(&[x, y]) {
                        for body in rows.values() {
                            Store::enqueue(&mut self.items.loading, session, member, body.clone());
                        }
                    }
                }
            }
        }
        // A placed object is already explored and the UI can omit the usual 134.
        let position = member.position;
        let mut nearby = Vec::new();
        for x in cx - 1..=cx + 1 {
            for y in cy - 1..=cy + 1 {
                if let Some(rows) = self.items.cartons.chunks.get(&[x, y]) {
                    for &square in rows.keys() {
                        if reachable(position, square)
                            && old.is_none_or(|p| !reachable(p, square))
                            && self.items.furniture.at(address(square)).is_some()
                        {
                            nearby.push(square);
                        }
                    }
                }
            }
        }
        for square in nearby {
            self.open_placed(session, square);
        }
    }

    /// Authorizes a fresh nearby view of `square` for `session` after placement.
    fn open_placed(&mut self, session: SessionId, square: Square) {
        if let Err(error) = self.open_station(session, slot(square)) {
            tracing::debug!(
                client_id = session.0,
                ?square,
                ?error,
                "placed carton view unavailable"
            );
        }
    }

    /// Validates and stages a complete ID 122 cursor `body` from `session`.
    ///
    /// # Errors
    ///
    /// Malformed or replayed requests do nothing. Refuse valid but unavailable
    /// operations without a misleading acceptance or completion.
    pub(super) fn furniture_action(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        let request = Furniture::decode(body, actor.id).map_err(|_| Error::Field)?;
        let reference = request.action;
        if !fresh(actor, reference, false) || actor.inventory.is_none() {
            return Err(Error::Field);
        }
        let mut duration = Duration::from_secs(2);
        let prepared = self
            .items
            .prepare_carton(session, actor, request, duration)
            .and_then(|proposal| {
                if let Some(Transfer::Carton(edit)) = &proposal.1.transfer
                    && matches!(edit.after.location, Position::Placed(_))
                    && blocked(&self.index, &self.members, edit.square)
                {
                    return Err(Error::Index);
                }
                Ok(proposal)
            });
        let mut reject = || {
            let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
            actor.completed[0] = Some(reference);
            Self::refuse(actor, reference, false)
        };
        let (accept, mut pending) = match prepared {
            Ok(change) => change,
            Err(error) => {
                tracing::debug!(
                    client_id = session.0,
                    action = reference.0,
                    ?error,
                    "declined furniture operation"
                );
                return reject();
            }
        };
        let event = pending.event;
        if !self.events.permits(event, Edit::Duration(&mut duration)) {
            return reject();
        }
        let accept = if duration == Duration::from_secs(2) {
            accept
        } else {
            if !(Duration::from_millis(10)..=Duration::from_secs(30)).contains(&duration)
                || !duration.subsec_nanos().is_multiple_of(1_000_000)
            {
                self.events.emit(Notice::Rejected(event));
                return reject();
            }
            pending.deadline = Instant::now() + duration;
            let player = self.members.get(&session).ok_or(Error::Index)?.id;
            encode(Packet::TimedResult {
                action: reference,
                player,
                duration: Some(i64::try_from(duration.as_millis()).map_err(|_| Error::Length)?),
            })?
        };
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        if !actor.mailbox.inventory(accept, 1) {
            self.events.emit(Notice::Rejected(event));
            return Err(Error::Length);
        }
        self.items.pending.insert(session, pending);
        self.events.emit(Notice::Started(event, duration));
        Ok(())
    }

    /// Publishes one durable `edit` and removes all prior view permissions.
    ///
    /// The initiating `session` receives the update in its private ordered replies.
    pub(super) fn publish_carton(&mut self, session: SessionId, edit: &Change) {
        let pickup = matches!(edit.after.location, Position::Carried(_));
        let applied = match (edit.before.location, edit.after.location) {
            (Position::Placed(_), Position::Carried(package)) => {
                self.items
                    .furniture
                    .pick_up(edit.before, package, &[Some(0)])
            }
            (Position::Carried(package), Position::Placed(destination)) => self
                .items
                .furniture
                .place(edit.before, package, destination),
            _ => Err(world::furniture::Error::Stale),
        };
        if applied != Ok(edit.after) {
            tracing::error!(?applied,expected=?edit.after,"committed furniture layout diverged");
            if let Some(actor) = self.members.get_mut(&session) {
                actor.changes = None;
            }
            return;
        }
        let square = edit.square;
        let key = slot(square);
        if let Some(old) = self.items.stations.remove(&key) {
            for viewer in old.viewers {
                if let Some(visits) = self.items.visits.get_mut(&viewer) {
                    visits.retain(|v| *v != key);
                }
                if let Some(missed) = self.items.missed.get_mut(&viewer) {
                    missed.remove(&key);
                }
            }
        }
        self.items.cartons.update(
            square,
            pickup != (address(square) == edit.before.origin),
            edit.update.clone(),
        );
        let mut open = Vec::new();
        let (Ok(x), Ok(y)) = (u16::try_from(square.x), u16::try_from(square.y)) else {
            return;
        };
        for id in self.index.observers_at([x, y]) {
            let Some(actor) = self.members.get_mut(&id) else {
                continue;
            };
            if id != session && in_floor_window(actor, square) {
                Store::enqueue(&mut self.items.loading, id, actor, edit.update.clone());
            }
            if !pickup && reachable(actor.position, square) {
                open.push(id);
            }
        }
        for id in open {
            self.open_placed(id, square);
        }
    }
}

/// Returns the sole supported above-floor address for `square`.
fn address(square: Square) -> Address {
    Address {
        square: [square.x, square.y, i32::from(square.z)],
        object: 1,
    }
}

/// Returns the primary compartment of a standalone carton on `square`.
fn slot(square: Square) -> StationKey {
    StationKey {
        square,
        object: 1,
        index: 0,
    }
}

/// Read-only staging against the authoritative map and inventory.
impl Store {
    /// Builds private and public replies for `request` by `actor` in `session`.
    ///
    /// # Errors
    ///
    /// Rejects missing authorization, busy squares, incorrect sprites or owners,
    /// stale assemblies, invalid `duration` or unrepresentable inventory changes.
    fn prepare_carton(
        &self,
        session: SessionId,
        actor: &Presence,
        request: Furniture<'_>,
        duration: Duration,
    ) -> Result<(Body, Pending), Error> {
        let (owner, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let [x, y, z] = request.square;
        let square = Square {
            x,
            y,
            z: i8::try_from(z).map_err(|_| Error::Index)?,
        };
        if !reachable(actor.position, square)
            || self.occupied.contains(&square)
            || self.square(square).next().is_some()
            || self.loading.contains_key(&session)
            || self.opening.contains_key(&slot(square))
            || self
                .pending
                .values()
                .any(|p| p.transfer.as_ref().is_some_and(|v| v.reserves(square)))
        {
            return Err(Error::Index);
        }
        let id = actor.id;
        let action = request.action;
        let destination = address(square);
        // Check the cursor against the live object before cloning a character,
        // allocating an item identity or serializing any intended changes.
        let before = match request.mode {
            FurnitureMode::Pickup(1) => self.furniture.at(destination),
            FurnitureMode::Place(item) => self.furniture.held(Package {
                owner: *owner,
                item: item.0,
            }),
            _ => return Err(Error::Field),
        }
        .ok_or(Error::Index)?;
        let expected = SpriteId(sprite(before.origin).ok_or(Error::Field)?);
        if box_key(expected) != Some(request.sprite) || chest_face(expected) != request.direction {
            return Err(Error::Field);
        }
        let mut next = inventory.clone();
        let mut replies = Vec::with_capacity(3);
        let root = Container::Inventory(Actor::Online(id));
        let (after, item, update) = match request.mode {
            FurnitureMode::Pickup(1) => {
                let station = self.stations.get(&slot(square)).ok_or(Error::Index)?;
                // Only pristine, server-created packages are represented in this layout.
                // Repacking retains the stable origin and regenerates the same fixed
                // condition and health on placement. No client mod data is imported.
                if station.binding != Some(before)
                    || !station.viewers.contains(&session)
                    || self
                        .missed
                        .get(&session)
                        .is_some_and(|m| m.contains_key(&slot(square)))
                {
                    return Err(Error::Index);
                }
                let item = instance()?;
                let package = Package {
                    owner: *owner,
                    item: item.0,
                };
                let after = self
                    .furniture
                    .preview_pickup(before, package, &[Some(station.state.contents.len())])
                    .map_err(|_| Error::Field)?;
                let carton = Clothing::carton(
                    item,
                    expected.0,
                    self.cartons.definitions.as_deref().ok_or(Error::Field)?,
                )?;
                replies.push(encode(Packet::Add {
                    target: root,
                    groups: vec![Group {
                        item: carton.item(),
                        second: None,
                    }],
                })?);
                next.insert(carton)?;
                let update = notification(before.origin, square, true)?;
                replies.push(update.clone());
                (after, item, update)
            }
            FurnitureMode::Place(item) => {
                let package = Package {
                    owner: *owner,
                    item: item.0,
                };
                let after = self
                    .furniture
                    .preview_placement(before, package, destination)
                    .map_err(|_| Error::Index)?;
                if inventory.held(item) || next.take(item)?.carton_sprite() != Some(expected.0) {
                    return Err(Error::Field);
                }
                let update = notification(before.origin, square, false)?;
                replies.push(update.clone());
                replies.push(encode(Packet::Remove { target: root, item })?);
                (after, item, update)
            }
            _ => return Err(Error::Field),
        };
        let event = Event {
            session,
            action: Action::Furniture {
                reference: action,
                origin: before.origin,
                square,
                item,
                pickup: matches!(request.mode, FurnitureMode::Pickup(_)),
            },
        };
        let result = |duration| {
            encode(Packet::TimedResult {
                action,
                player: id,
                duration,
            })
        };
        replies.push(result(None)?);
        let accept = result(Some(
            i64::try_from(duration.as_millis()).map_err(|_| Error::Length)?,
        ))?;
        Ok((
            accept,
            Pending {
                event,
                reference: action,
                deadline: Instant::now() + duration,
                next,
                appearance: None,
                clothing: None,
                visuals: None,
                hands: None,
                transaction: false,
                replies,
                transfer: Some(Transfer::Carton(Arc::new(Change {
                    before,
                    after,
                    square,
                    item,
                    update,
                }))),
                placements: Vec::new(),
                result: None,
            },
        ))
    }
}
