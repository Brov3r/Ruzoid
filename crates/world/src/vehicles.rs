//! Catalog-validated vehicle identities and sparse state for one world reset.
//!
//! Components are bound by script names. Compact internal keys never carry
//! network meaning. An absent condition or passenger is not a default value.
//!
//! # Examples
//!
//! ```
//! use std::sync::Arc;
//! use world::vehicles::{Catalog, Fleet, Wreck};
//! use world::simulation::PlayerId;
//! let parts = ["SeatFrontLeft".to_owned(), "Engine".to_owned()];
//! let seats = ["FrontLeft".to_owned()];
//! let mut models = Catalog::new(&parts, &seats)?;
//! models.register("CarNormal", &parts, &seats)?;
//! models.register("SUVBurnt", &[], &[])?;
//! let mut fleet = Fleet::new(Arc::new(models));
//! fleet.restore(12, "CarNormal", [123.5, 321.0, 0.0])?;
//! assert!(!fleet.door_clear([123, 321], PlayerId(3)));
//! fleet.set_condition(12, "Engine", 72)?;
//! fleet.seat(12, "FrontLeft", PlayerId(4))?;
//! assert_eq!(fleet.condition(12, "Engine"), Some(72));
//! assert_eq!(fleet.occupant(12, "FrontLeft"), Some(PlayerId(4)));
//! assert_eq!(fleet.passenger(12, 0), Some(PlayerId(4)));
//! assert!(fleet.is_seated(PlayerId(4)));
//! fleet.restore(13, "SUVBurnt", [8.5, 23.0, 0.0])?;
//! assert!(!fleet.has_wrecks());
//! let wreck = Wreck {
//!     rotation: [0.0, 1.0], color: [0.25, 0.5, 0.75], key_id: 7, mechanical_id: 42,
//! };
//! fleet.restore_wreck(13, wreck)?;
//! assert!(fleet.has_wrecks());
//! assert_eq!(fleet.wreck(13), Some(&wreck));
//! assert_eq!(fleet.wrecks_at([1, 2]).next().map(|(id, _, _)| id), Some(13));
//! # Ok::<(), world::vehicles::Error>(())
//! ```

pub mod driving;
pub mod geometry;
mod parking;

use crate::simulation::{PlayerId, valid_position};
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    sync::Arc,
};
use thiserror::Error;

/// Why an input was rejected before changing the index. See [crate::vehicles].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Error {
    /// Invalid or duplicate catalog identifier or missing component declaration.
    #[error("invalid vehicle catalog binding")]
    Catalog,
    /// Unknown model, duplicate identity, invalid position, ID or static wreck.
    #[error("invalid vehicle instance")]
    Instance,
    /// Unknown, duplicate or invalid condition for a part of this model.
    #[error("invalid vehicle part condition")]
    Part,
    /// Undeclared or occupied seat, invalid account or already seated character.
    #[error("invalid vehicle passenger")]
    Passenger,
}

/// Validates a short unqualified script `name` from the normalized catalog.
fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Name-to-bit lookup for one independent component namespace.
#[derive(Default)]
struct Names(
    /// Validated short name and internal bit number.
    HashMap<Box<str>, u8>,
);

/// Internal component keys are limited to one word per model and category.
impl Names {
    /// Interns the unique names in `names` once for all models.
    ///
    /// # Errors
    ///
    /// Rejects empty, ambiguous, malformed or oversized dictionaries.
    fn new(names: &[String]) -> Result<Self, Error> {
        if !(1..=64).contains(&names.len()) {
            return Err(Error::Catalog);
        }
        let mut keys = HashMap::with_capacity(names.len());
        for (i, name) in names.iter().enumerate() {
            let bit = u8::try_from(i).map_err(|_| Error::Catalog)?;
            if !valid_name(name) || keys.insert(name.as_str().into(), bit).is_some() {
                return Err(Error::Catalog);
            }
        }
        Ok(Self(keys))
    }

    /// Builds a model mask for the exact `members` declared in this namespace.
    ///
    /// # Errors
    ///
    /// Rejects repeated or unknown references.
    fn mask(&self, members: &[String]) -> Result<u64, Error> {
        let mut result = 0;
        for name in members {
            let &bit = self.0.get(name.as_str()).ok_or(Error::Catalog)?;
            if result & (1_u64 << bit) != 0 {
                return Err(Error::Catalog);
            }
            result |= 1_u64 << bit;
        }
        Ok(result)
    }

    /// Returns the key for `name` only if declared in this model's `mask`.
    fn key(&self, name: &str, mask: u64) -> Option<u8> {
        self.0
            .get(name)
            .copied()
            .filter(|bit| mask & (1_u64 << bit) != 0)
    }
}

/// Component sets declared by one expanded vehicle script.
struct Model {
    /// Part names interned against the shared part dictionary.
    parts: u64,
    /// Passenger names interned independently of the part dictionary.
    seats: u64,
    /// Interned passenger keys in this script's declaration order.
    order: Box<[u8]>,
}

/// Shared script declarations for all saved instances. See [crate::vehicles].
#[derive(Default)]
pub struct Catalog {
    /// Case-sensitive model names and their component sets.
    models: HashMap<Arc<str>, Model>,
    /// Short part names shared by all models.
    parts: Names,
    /// Short passenger names shared by all models.
    seats: Names,
}

/// Builds the compact component index before any instances are admitted.
impl Catalog {
    /// Registers the global `parts` and `seats` dictionaries. See [crate::vehicles].
    ///
    /// # Errors
    ///
    /// Rejects invalid or repeated names, empty groups and more than 64 names per group.
    pub fn new(parts: &[String], seats: &[String]) -> Result<Self, Error> {
        Ok(Self {
            models: HashMap::new(),
            parts: Names::new(parts)?,
            seats: Names::new(seats)?,
        })
    }

    /// Binds the declared `parts` and `seats` of `name`. See [crate::vehicles].
    ///
    /// # Errors
    ///
    /// Rejects duplicates, undeclared components and passenger places without a seat part.
    pub fn register(
        &mut self,
        name: &str,
        parts: &[String],
        seats: &[String],
    ) -> Result<(), Error> {
        if !valid_name(name) || self.models.contains_key(name) {
            return Err(Error::Catalog);
        }
        let parts = self.parts.mask(parts)?;
        let passengers = self.seats.mask(seats)?;
        let order = seats
            .iter()
            .map(|name| self.seats.key(name, passengers).ok_or(Error::Catalog))
            .collect::<Result<Box<[_]>, _>>()?;
        if seats
            .iter()
            .any(|name| self.parts.key(&format!("Seat{name}"), parts).is_none())
        {
            return Err(Error::Catalog);
        }
        self.models.insert(
            Arc::from(name),
            Model {
                parts,
                seats: passengers,
                order,
            },
        );
        Ok(())
    }
}

/// A persistent vehicle identity within one world reset.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct VehicleId(
    /// An index from 0 through 32,766 in the client's vehicle map.
    i16,
);

/// Explicit saved state for a static wreck. See [crate::vehicles].
///
/// [Fleet::restore_wreck] checks these values and the owning model before indexing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wreck {
    /// Y and W of a unit rotation quaternion with X and Z fixed at zero.
    pub rotation: [f32; 2],
    /// Hue, saturation and value in the inclusive unit interval.
    pub color: [f32; 3],
    /// Nonnegative key identifier.
    pub key_id: i32,
    /// Nonnegative mechanical identifier.
    pub mechanical_id: i32,
}

/// Checks saved values before publishing either index.
impl Wreck {
    /// Accepts only finite values and a squared rotation length within 0.00001 of one.
    fn valid(&self) -> bool {
        let [y, w] = self.rotation;
        self.key_id >= 0
            && self.mechanical_id >= 0
            && self.color.iter().all(|v| (0.0..=1.0).contains(v))
            && self.rotation.iter().all(|v| (-1.0..=1.0).contains(v))
            && (y * y + w * w - 1.0).abs() <= 0.00001
    }
}

/// One parked vehicle with sparse part and seat state. See [crate::vehicles].
pub struct Vehicle {
    /// Shared script name, independent of any client-provided identifier.
    model: Arc<str>,
    /// Absolute tile X, Y and signed floor.
    position: [f32; 3],
    /// Only conditions explicitly supplied by a trusted save.
    parts: Vec<(u8, u8)>,
    /// Character identities by local passenger key.
    seats: Vec<(u8, PlayerId)>,
}

/// Read-only state accessible to the tick and visibility checks.
impl Vehicle {
    /// Returns the exact short script name. See [crate::vehicles].
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Returns absolute X, Y and floor in tiles. See [crate::vehicles].
    pub fn position(&self) -> [f32; 3] {
        self.position
    }
}

/// Owned vehicle state for the current reset. See [crate::vehicles].
#[derive(Default)]
pub struct Fleet {
    /// A single immutable set of declarations shared with the loader.
    catalog: Arc<Catalog>,
    /// Constant-time request lookup without iteration over scripts or other vehicles.
    instances: HashMap<VehicleId, Vehicle>,
    /// No character may occupy two seats across the fleet.
    passengers: HashSet<PlayerId>,
    /// Occupied chunks of all parked instances, including ordinary vehicles.
    occupied: HashSet<[u32; 2]>,
    /// Only instances explicitly restored as static wrecks have an entry.
    wrecks: HashMap<VehicleId, Wreck>,
    /// Wreck IDs grouped by the exact bits of integral 8-tile chunk coordinates.
    wreck_chunks: HashMap<[u32; 2], Vec<VehicleId>>,
}

/// Validated restore operations and read-only lookups.
impl Fleet {
    /// Starts an empty fleet for the shared `catalog`. See [crate::vehicles].
    pub fn new(catalog: Arc<Catalog>) -> Self {
        Self {
            catalog,
            instances: HashMap::new(),
            passengers: HashSet::new(),
            occupied: HashSet::new(),
            wrecks: HashMap::new(),
            wreck_chunks: HashMap::new(),
        }
    }

    /// Reports whether this reset contains no saved vehicles. See [crate::vehicles].
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// Checks for a standing `actor` and no vehicles near a door on `tile`.
    ///
    /// The inclusive chunk range follows the client's obstruction query.
    /// Any vehicle in those chunks denies interaction until exact vehicle
    /// shadows are available. Invalid XY coordinates fail closed.
    /// See the [module example](crate::vehicles).
    pub fn door_clear(&self, tile: [i32; 2], actor: PlayerId) -> bool {
        let [Ok(x), Ok(y)] = tile.map(u16::try_from) else {
            return false;
        };
        let range = |v: u16| v.saturating_sub(1) / 8..=v.saturating_add(1).div_ceil(8);
        !self.passengers.contains(&actor)
            && (self.occupied.is_empty()
                || range(x).all(|cx| {
                    range(y).all(|cy| {
                        !self
                            .occupied
                            .contains(&[cx, cy].map(|v| f32::from(v).to_bits()))
                    })
                }))
    }

    /// Reports whether any saved wreck can enter a viewer's range. See [crate::vehicles].
    pub fn has_wrecks(&self) -> bool {
        !self.wrecks.is_empty()
    }

    /// Resolves `id`, returning no vehicle for unknown or invalid IDs. See [crate::vehicles].
    pub fn get(&self, id: i16) -> Option<&Vehicle> {
        self.instances.get(&VehicleId(id))
    }

    /// Restores a parked `id` with script `name` and absolute tile `position`. See [crate::vehicles].
    ///
    /// # Errors
    ///
    /// Rejects IDs outside 0 through 32,766, duplicates, undeclared scripts and invalid positions.
    pub fn restore(&mut self, id: i16, name: &str, position: [f32; 3]) -> Result<(), Error> {
        // VehicleIDMap.resize caps the client array at i16::MAX entries.
        if !(0..i16::MAX).contains(&id) || !valid_position(position) {
            return Err(Error::Instance);
        }
        let (model, _) = self
            .catalog
            .models
            .get_key_value(name)
            .ok_or(Error::Instance)?;
        let Entry::Vacant(slot) = self.instances.entry(VehicleId(id)) else {
            return Err(Error::Instance);
        };
        slot.insert(Vehicle {
            model: model.clone(),
            position,
            parts: Vec::new(),
            seats: Vec::new(),
        });
        let [x, y, _] = position;
        self.occupied
            .insert([x, y].map(|v| (v / 8.0).floor().abs().to_bits()));
        Ok(())
    }

    /// Binds an explicit `wreck` to a parked ground-level `id`. See [crate::vehicles].
    ///
    /// The supported models are `SUVBurnt`, `PickupSpecialBurnt`,
    /// `PickUpVanBurnt` and `CarNormalBurnt`.
    /// The rotation's squared length must be within 0.00001 of one.
    ///
    /// # Errors
    ///
    /// Leaves both indexes unchanged on missing or duplicate owners, unsupported
    /// models, declared components or invalid position, rotation, color or IDs.
    pub fn restore_wreck(&mut self, id: i16, wreck: Wreck) -> Result<(), Error> {
        let vehicle = self.get(id).ok_or(Error::Instance)?;
        let [x, y, z] = vehicle.position();
        let model = self
            .catalog
            .models
            .get(&vehicle.model)
            .ok_or(Error::Catalog)?;
        if z != 0.0
            || !matches!(
                vehicle.model(),
                "SUVBurnt" | "PickupSpecialBurnt" | "PickUpVanBurnt" | "CarNormalBurnt"
            )
            || model.parts != 0
            || model.seats != 0
            || !wreck.valid()
        {
            return Err(Error::Instance);
        }
        let id = VehicleId(id);
        let Entry::Vacant(slot) = self.wrecks.entry(id) else {
            return Err(Error::Instance);
        };
        // Positions are nonnegative. Normalize negative zero for hashing.
        let chunk = [x, y].map(|v| (v / 8.0).floor().abs().to_bits());
        self.wreck_chunks.entry(chunk).or_default().push(id);
        slot.insert(wreck);
        Ok(())
    }

    /// Returns explicit static state for `id`, absent for ordinary or unknown vehicles.
    ///
    /// See the [module example](crate::vehicles).
    pub fn wreck(&self, id: i16) -> Option<&Wreck> {
        self.wrecks.get(&VehicleId(id))
    }

    /// Visits just the static wrecks in the 8-tile XY `chunk`. See [crate::vehicles].
    ///
    /// Yields each ID, parked vehicle and wreck once in restore order without
    /// allocating. Unoccupied and out-of-world chunks yield no records.
    pub fn wrecks_at(&self, chunk: [i32; 2]) -> impl Iterator<Item = (i16, &Vehicle, &Wreck)> {
        let [x, y] = chunk.map(u16::try_from);
        x.ok()
            .zip(y.ok())
            .and_then(|(x, y)| {
                let key = [x, y].map(|v| f32::from(v).to_bits());
                self.wreck_chunks.get(&key)
            })
            .into_iter()
            .flatten()
            .filter_map(|&id| Some((id.0, self.instances.get(&id)?, self.wrecks.get(&id)?)))
    }

    /// Records a saved `condition` for `part` of `id` once. See [crate::vehicles].
    ///
    /// # Errors
    ///
    /// Rejects missing vehicles, undeclared or repeated parts and values above 100.
    pub fn set_condition(&mut self, id: i16, part: &str, condition: u8) -> Result<(), Error> {
        let vehicle = self
            .instances
            .get_mut(&VehicleId(id))
            .ok_or(Error::Instance)?;
        let model = self
            .catalog
            .models
            .get(&vehicle.model)
            .ok_or(Error::Catalog)?;
        let key = self
            .catalog
            .parts
            .key(part, model.parts)
            .ok_or(Error::Part)?;
        if condition > 100 || vehicle.parts.iter().any(|(i, _)| *i == key) {
            return Err(Error::Part);
        }
        vehicle.parts.push((key, condition));
        Ok(())
    }

    /// Binds `player` to a declared `seat` in vehicle `id`. See [crate::vehicles].
    ///
    /// # Errors
    ///
    /// Rejects missing vehicles, unknown or occupied seats and invalid or repeated accounts.
    pub fn seat(&mut self, id: i16, seat: &str, player: PlayerId) -> Result<(), Error> {
        let vehicle = self
            .instances
            .get_mut(&VehicleId(id))
            .ok_or(Error::Instance)?;
        let model = self
            .catalog
            .models
            .get(&vehicle.model)
            .ok_or(Error::Catalog)?;
        let key = self
            .catalog
            .seats
            .key(seat, model.seats)
            .ok_or(Error::Passenger)?;
        if player.0 <= 0
            || vehicle.seats.iter().any(|(i, _)| *i == key)
            || !self.passengers.insert(player)
        {
            return Err(Error::Passenger);
        }
        vehicle.seats.push((key, player));
        Ok(())
    }

    /// Returns a saved condition for `part` of `id`, or none if absent. See [crate::vehicles].
    pub fn condition(&self, id: i16, part: &str) -> Option<u8> {
        let vehicle = self.get(id)?;
        let key = self.catalog.parts.0.get(part)?;
        vehicle
            .parts
            .iter()
            .find(|(i, _)| i == key)
            .map(|(_, value)| *value)
    }

    /// Resolves `ordinal` in the passenger declaration order of vehicle `id`.
    ///
    /// Returns no character for an unknown vehicle, invalid ordinal or vacant
    /// seat. The global passenger dictionary can have a different order.
    /// See the [fleet example](crate::vehicles).
    pub fn passenger(&self, id: i16, ordinal: u8) -> Option<PlayerId> {
        let vehicle = self.get(id)?;
        let model = self.catalog.models.get(&vehicle.model)?;
        let key = model.order.get(usize::from(ordinal))?;
        vehicle
            .seats
            .iter()
            .find(|(i, _)| i == key)
            .map(|(_, player)| *player)
    }

    /// Returns whether `player` has a saved place anywhere in this fleet.
    ///
    /// See the [fleet example](crate::vehicles).
    pub fn is_seated(&self, player: PlayerId) -> bool {
        self.passengers.contains(&player)
    }

    /// Returns the saved occupant of `seat` in `id`, or none if absent. See [crate::vehicles].
    pub fn occupant(&self, id: i16, seat: &str) -> Option<PlayerId> {
        let vehicle = self.get(id)?;
        let key = self.catalog.seats.0.get(seat)?;
        vehicle
            .seats
            .iter()
            .find(|(i, _)| i == key)
            .map(|(_, player)| *player)
    }
}

#[cfg(test)]
#[path = "../tests/unit/vehicles.rs"]
mod tests;
