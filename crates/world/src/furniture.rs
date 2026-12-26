//! Sparse locations of single-tile storage furniture within one world reset.
//!
//! A base object keeps its original address as its storage identity. Only
//! changed objects allocate memory. The owner checks the sprite, placement,
//! inventory, permissions and reach before accepting a change. Compartment
//! counts must come from the authoritative contents, never the action cursor.
//!
//! # Examples
//!
//! ```
//! use world::{furniture::{Address, Layout, Package}, simulation::PlayerId};
//! let origin = Address { square: [10608,9964,1], object: 1 };
//! let mut layout = Layout::default();
//! let source = layout.at(origin).ok_or("missing object")?;
//! let package = Package { owner: PlayerId(7), item: 512 };
//! let held = layout.pick_up(source, package, &[Some(0)])?;
//! assert!(layout.at(origin).is_none());
//! let placed = layout.place(held, package, origin)?;
//! assert_eq!(placed.origin, origin);
//! assert_ne!(placed.version, source.version);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use crate::{simulation::PlayerId, storage};
use std::collections::HashMap;

/// Finds an unambiguous single-object tile or adjacent clear floor in the base map.
fn tile(address: Address) -> Option<u8> {
    if address.object != 1 {
        return None;
    }
    let [x, y, z] = address.square;
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let key = [a, b, c, d, i8::try_from(z).ok()?.to_be_bytes()[0]];
    let tiles = &storage::catalog()?.sites;
    let i = tiles.binary_search_by(|row| row[..5].cmp(&key)).ok()?;
    tiles.get(i).map(|[_, _, _, _, _, kind]| *kind)
}

/// Returns the exact furniture sprite for `origin`, if movable. See [crate::furniture].
pub fn sprite(origin: Address) -> Option<i32> {
    match tile(origin)? {
        id @ 1..=4 => Some(95247 + i32::from(id)),
        5 => Some(54307),
        6 => Some(5136),
        7 => Some(5139),
        8 => Some(193536),
        9 => Some(193537),
        10 => Some(193544),
        11 => Some(193545),
        id @ 12..=15 => Some(95248 + i32::from(id)),
        _ => None,
    }
}

/// Tests a bare floor `destination` against base geometry. See [crate::furniture].
///
/// The caller must additionally check occupancy, reach and active claims.
pub fn allowed(destination: Address) -> bool {
    tile(destination) == Some(0)
}

/// Reports glass obstruction by a verified movable object's `origin`.
///
/// The scanner checks each supported variant against its collision
/// properties. A bare destination or unknown origin returns nothing.
/// The caller checks whether the object is actually at the landing.
///
/// # Examples
///
/// ```
/// use world::furniture::{Address, blocks_glass};
/// let carton = Address { square: [451, 9798, 1], object: 1 };
/// assert_eq!(blocks_glass(carton), Some(true));
/// ```
pub fn blocks_glass(origin: Address) -> Option<bool> {
    match tile(origin)? {
        1..=11 => Some(true),
        12..=15 => Some(false),
        _ => None,
    }
}

/// Location in the ordered object list of a loaded tile. See [crate::furniture].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Address {
    /// World tile X, Y and signed floor.
    pub square: [i32; 3],
    /// Object index including the floor.
    pub object: i16,
}

/// A furniture instance in a player's root inventory. See [crate::furniture].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Package {
    /// Account owning the wrapped item.
    pub owner: PlayerId,
    /// Unique positive inventory instance ID reserved by the server.
    pub item: i32,
}

/// Current exclusive location of an object. See [crate::furniture].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Location {
    /// One object on a loaded or persisted square.
    Placed(
        /// Current address, independent of the original storage key.
        Address,
    ),
    /// Removed from the map and bound to an inventory instance.
    Carried(
        /// Exact account and instance required for placement.
        Package,
    ),
}

/// Immutable comparison token for a two-phase move. See [crate::furniture].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    /// Stable key shared by every compartment of this object.
    pub origin: Address,
    /// Zero for base objects. Increases on both pickup and placement.
    pub version: u64,
    /// The one location associated with this revision.
    pub location: Location,
}

/// A refused location change leaves the layout untouched. See [crate::furniture].
#[derive(Clone, Copy, PartialEq, Eq, Debug, thiserror::Error)]
pub enum Error {
    /// The address, item, owner or expected revision no longer matches.
    #[error("stale furniture identity or location")]
    Stale,
    /// An unexplored, missing or nonempty compartment prevents pickup.
    #[error("all furniture compartments must be explored and empty")]
    Contents,
    /// The destination is already occupied or would shift known indices.
    #[error("invalid or occupied furniture target")]
    Occupied,
}

/// Changed storage objects and reverse indices for one tick owner. See [crate::furniture].
#[derive(Default)]
pub struct Layout {
    /// Includes removed originals, preventing base respawn even after returning home.
    states: HashMap<Address, State>,
    /// At most one relocated object per supported square.
    placed: HashMap<[i32; 3], Address>,
    /// One inventory item can never wrap two different objects.
    carried: HashMap<i32, Address>,
}

/// Lookup and exclusive movement of already-authorized single-tile objects.
impl Layout {
    /// Tests the committed obstruction on a recognized movable `square`.
    ///
    /// Both standing boxes and placed crates block movement. A carried
    /// item, an empty destination or a small chest leaves the tile clear.
    /// Only call this for the movable layer. Fixed objects are independent.
    /// See the [placement example](crate::furniture).
    pub fn blocks_movement(&self, square: [i32; 3]) -> bool {
        self.at(Address { square, object: 1 })
            .and_then(|state| blocks_glass(state.origin))
            .unwrap_or(false)
    }

    /// Returns changed objects, including carried instances. See [crate::furniture].
    pub fn changes(&self) -> impl Iterator<Item = State> + '_ {
        self.states.values().copied()
    }

    /// Returns the number of carried objects for an ownership audit. See [crate::furniture].
    pub fn carried_count(&self) -> usize {
        self.carried.len()
    }

    /// Installs a durable `state` before admitting any player. See [crate::furniture].
    ///
    /// # Errors
    ///
    /// Rejects invalid origins, revisions, locations and duplicate object or item identities.
    pub fn restore(&mut self, state: State) -> Result<(), Error> {
        let origin = state.origin;
        if state.version == 0
            || self.states.contains_key(&origin)
            || sprite(origin).is_none()
            || storage::lookup(origin.square, origin.object, 0).is_none()
        {
            return Err(Error::Stale);
        }
        match state.location {
            Location::Placed(address) => {
                if !state.version.is_multiple_of(2)
                    || self.placed.contains_key(&address.square)
                    || (address != origin && !allowed(address))
                {
                    return Err(Error::Occupied);
                }
                self.placed.insert(address.square, origin);
            }
            Location::Carried(package) => {
                if state.version.is_multiple_of(2)
                    || package.owner.0 <= 0
                    || package.item <= 0
                    || self.carried.contains_key(&package.item)
                {
                    return Err(Error::Stale);
                }
                self.carried.insert(package.item, origin);
            }
        }
        self.states.insert(origin, state);
        Ok(())
    }

    /// Resolves `address` to a stable identity or returns no object. See [crate::furniture].
    pub fn at(&self, address: Address) -> Option<State> {
        if let Some(origin) = self.placed.get(&address.square) {
            return self
                .states
                .get(origin)
                .copied()
                .filter(|s| s.location == Location::Placed(address));
        }
        if self.states.contains_key(&address) {
            return None;
        }
        storage::lookup(address.square, address.object, 0)?;
        Some(State {
            origin: address,
            version: 0,
            location: Location::Placed(address),
        })
    }

    /// Resolves an inventory `package` by owner and instance. See [crate::furniture].
    pub fn held(&self, package: Package) -> Option<State> {
        let state = *self.states.get(self.carried.get(&package.item)?)?;
        (state.location == Location::Carried(package)).then_some(state)
    }

    /// Reports base or placed storage on `square` for floor placement checks.
    ///
    /// Vacated base tiles remain reserved until their full object order is known.
    /// See [crate::furniture].
    pub fn reserved(&self, square: [i32; 3]) -> bool {
        self.placed.contains_key(&square) || storage::occupied(square)
    }

    /// Plans taking an empty `source` off the map into one server-issued `package`.
    ///
    /// Each entry of `compartments` is an explored item count or absent for
    /// unexplored storage, in slot order. See [crate::furniture].
    ///
    /// # Errors
    ///
    /// Rejects stale snapshots, invalid packages, reused identities, squares
    /// with multiple storage objects and any missing, full or unexplored slot.
    pub fn preview_pickup(
        &self,
        source: State,
        package: Package,
        compartments: &[Option<usize>],
    ) -> Result<State, Error> {
        let Location::Placed(address) = source.location else {
            return Err(Error::Stale);
        };
        if self.at(address) != Some(source)
            || package.owner.0 <= 0
            || package.item <= 0
            || self.carried.contains_key(&package.item)
        {
            return Err(Error::Stale);
        }
        let origin = source.origin;
        let slots = 1 + usize::from(storage::lookup(origin.square, origin.object, 1).is_some());
        if compartments.len() != slots || compartments.iter().any(|count| *count != Some(0)) {
            return Err(Error::Contents);
        }
        if sprite(origin).is_none() || !storage::single(origin.square, origin.object) {
            return Err(Error::Occupied);
        }
        let next = State {
            origin,
            version: source.version.checked_add(1).ok_or(Error::Stale)?,
            location: Location::Carried(package),
        };
        Ok(next)
    }

    /// Applies a rechecked pickup of `source` into `package`. See [crate::furniture].
    ///
    /// # Errors
    ///
    /// Returns the same errors as [Self::preview_pickup] for stale identities
    /// or missing, unexplored or nonempty `compartments`.
    pub fn pick_up(
        &mut self,
        source: State,
        package: Package,
        compartments: &[Option<usize>],
    ) -> Result<State, Error> {
        let next = self.preview_pickup(source, package, compartments)?;
        let Location::Placed(address) = source.location else {
            return Err(Error::Stale);
        };
        self.placed.remove(&address.square);
        self.states.insert(source.origin, next);
        self.carried.insert(package.item, source.origin);
        Ok(next)
    }

    /// Plans consuming the matching `package` of `source` and places it at `destination`.
    ///
    /// The caller validates the actual floor and insertion index. Returning
    /// to the same original address retains the revision. See [crate::furniture].
    ///
    /// # Errors
    ///
    /// Rejects stale owners or revisions and invalid or occupied destinations.
    pub fn preview_placement(
        &self,
        source: State,
        package: Package,
        destination: Address,
    ) -> Result<State, Error> {
        if self.held(package) != Some(source) {
            return Err(Error::Stale);
        }
        let [x, y, z] = destination.square;
        if !(0..65536).contains(&x)
            || !(0..65536).contains(&y)
            || !(-32..=31).contains(&z)
            || !(1..=255).contains(&destination.object)
            || self.placed.contains_key(&destination.square)
            || (destination != source.origin
                && (!allowed(destination) || storage::occupied(destination.square)))
        {
            return Err(Error::Occupied);
        }
        let next = State {
            origin: source.origin,
            version: source.version.checked_add(1).ok_or(Error::Stale)?,
            location: Location::Placed(destination),
        };
        Ok(next)
    }

    /// Applies placement of `source` from `package` at `destination`. See [crate::furniture].
    ///
    /// # Errors
    ///
    /// Returns the same errors as [Self::preview_placement] on invalid addresses,
    /// stale revisions, mismatched packages or conflicting locations.
    pub fn place(
        &mut self,
        source: State,
        package: Package,
        destination: Address,
    ) -> Result<State, Error> {
        let next = self.preview_placement(source, package, destination)?;
        self.carried.remove(&package.item);
        self.states.insert(source.origin, next);
        self.placed.insert(destination.square, source.origin);
        Ok(next)
    }
}

#[cfg(test)]
#[path = "../tests/unit/furniture.rs"]
mod tests;
