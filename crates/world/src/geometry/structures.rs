//! Initial object ordinals and independently removable wall ownership.
//!
//! These lookups refer to the unmodified map. [crate::storage::prepare]
//! loads it before simulation. Direct library access initializes it on
//! first use. The live owner verifies current objects on both sides
//! before inserting or removing anything.
//!
//! # Examples
//!
//! ```
//! use world::geometry::{structures, terrain};
//! let host = [10676, 10314, 0];
//! assert_eq!(structures::count(host), Some(2));
//! if let (Some(wall), Some(mut tile)) = (structures::wall(host, 1), terrain::tile(host)) {
//!     assert!(!wall.north && tile.west && tile.cut_west);
//!     assert!(structures::only_floor(wall.opposite(host)));
//!     wall.remove(&mut tile);
//!     assert!(tile.floor && !tile.west && !tile.cut_west);
//! }
//! ```

use super::terrain::{self, Tile, contains, subset_size};

mod codec;

/// A verified wall with no independent attachments. See the [module example](self).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Wall {
    /// True for the north edge of the host, false for the west edge.
    pub north: bool,
}

/// Operations on one previously validated wall.
impl Wall {
    /// Returns the other endpoint of the edge at `host`, on the same level.
    ///
    /// Saturates unrepresentable caller coordinates. See [Wall].
    pub fn opposite(self, [x, y, z]: [i32; 3]) -> [i32; 3] {
        [
            x.saturating_sub(i32::from(!self.north)),
            y.saturating_sub(i32::from(self.north)),
            z,
        ]
    }

    /// Removes only the owned collision and cut from the host `tile`.
    ///
    /// Apply to the original host before adding any replacement wall.
    /// This does not mutate stored map data or validate authorization.
    /// See [Wall].
    pub fn remove(self, tile: &mut Tile) {
        if self.north {
            tile.north = false;
            tile.cut_north = false;
        } else {
            tile.west = false;
            tile.cut_west = false;
        }
    }
}

/// Returns the initial number of independent objects on `square`.
///
/// A known empty position has zero objects. Outside the map, on levels
/// without data and at unresolved placements, returns nothing. This
/// lookup does not include subsequent insertions or removals. See the
/// [module example](self).
pub fn count(square: [i32; 3]) -> Option<u8> {
    codec::count(codec::lookup(
        &super::embedded::directories()?.structures,
        square,
    )?)
}

/// Checks whether `square` initially has only a clear, solid floor.
///
/// This excludes stairs, water, movable furniture sites and additional
/// independently numbered objects such as curtains. Use the predicate
/// when insertion after a floor must also be an append. See the
/// [module example](self).
pub fn only_floor(square: [i32; 3]) -> bool {
    count(square) == Some(1)
        && terrain::tile(square).is_some_and(|t| {
            t == Tile {
                floor: true,
                vehicle_garage: t.vehicle_garage,
                ..Tile::default()
            }
        })
}

/// Resolves an ordinary single-axis wall at `square` and `index`.
///
/// Requires an unambiguous original object at ordinal one, exclusive
/// ownership of both collision and cut, and a clear opposite floor.
/// Returns nothing for unsupported addresses, frames, attached objects,
/// corners or an uncertain opposite side. See the [module example](self).
pub fn wall(square: [i32; 3], index: i16) -> Option<Wall> {
    if index != 1 {
        return None;
    }
    let wall = match codec::lookup(&super::embedded::directories()?.structures, square)? {
        codec::WALL_WEST => Wall { north: false },
        codec::WALL_NORTH => Wall { north: true },
        _ => return None,
    };
    let host = terrain::tile(square)?;
    let expected = Tile {
        floor: true,
        west: !wall.north,
        north: wall.north,
        cut_west: !wall.north,
        cut_north: wall.north,
        vehicle_garage: host.vehicle_garage,
        ..Tile::default()
    };
    (host == expected && only_floor(wall.opposite(square))).then_some(wall)
}

#[cfg(test)]
#[path = "../../tests/unit/geometry/structures.rs"]
mod tests;
