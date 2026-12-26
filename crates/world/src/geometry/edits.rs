//! Persistent replacements for indexed edges in a single map reset.
//!
//! The physical square owns the object slot. The opening still owns collision
//! when a plank is installed across a chunk boundary.
//!
//! # Examples
//!
//! ```
//! use world::geometry::edits::{Record, Shape};
//! let board = Record {
//!     host: [8, 8, 0], index: 2, north: true,
//!     shape: Shape::Boards { opposite: true, planks: [1000, 0, 0, 0] },
//! };
//! assert_eq!(board.square(), [8, 7, 0]);
//! assert_eq!(board.ordinal(), Some(1));
//! assert_eq!(board.opposite(), [8, 7, 0]);
//! assert!(!Record { index: -1, ..board }.valid());
//! ```

use super::{
    WindowCondition,
    collision::{NORTH, Surface, WEST},
    pane, single_door, structures, terrain, window_placement,
};

/// Absolute state on one physical square. See the [module example](self).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shape {
    /// A demolished base wall leaves the original floor in place.
    Removed,
    /// An intact wooden frame or wall.
    Wall {
        /// Zero for a frame, one through three for solid construction.
        level: u8,
        /// Initial health including the builder's skill.
        health: i32,
    },
    /// A single side of an indexed opening.
    Boards {
        /// True when the object is across the edge from its owner.
        opposite: bool,
        /// Health in installation order, followed by empty slots.
        planks: [i16; 4],
    },
}

/// One reset-local delta from the original terrain. See the [module example](self).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Record {
    /// Owner of the west or north edge, including the signed level.
    pub host: [i32; 3],
    /// Original or built wall ordinal, or the supporting window or door ordinal.
    pub index: i16,
    /// Selects the north edge when true and west otherwise.
    pub north: bool,
    /// Absolute replacement or deletion.
    pub shape: Shape,
}

/// Resolves direction, ownership and the exact slot independently of network input.
impl Record {
    /// Returns the other side of the edge, saturating invalid coordinates. See [Record].
    pub fn opposite(self) -> [i32; 3] {
        structures::Wall { north: self.north }.opposite(self.host)
    }

    /// Returns the physical square used as the durable key. See [Record].
    pub fn square(self) -> [i32; 3] {
        if matches!(self.shape, Shape::Boards { opposite: true, .. }) {
            self.opposite()
        } else {
            self.host
        }
    }

    /// Returns the physical insertion or removal ordinal, absent on overflow. See [Record].
    pub fn ordinal(self) -> Option<i16> {
        match self.shape {
            Shape::Boards { opposite: true, .. } => Some(1),
            Shape::Boards { .. } => self.index.checked_add(1),
            _ => Some(self.index),
        }
    }

    /// Checks the immutable map, direction, placement order and representable health.
    ///
    /// The caller checks mutable reservations, tools and access separately. See [Record].
    pub fn valid(self) -> bool {
        if !(0..=126).contains(&self.index) {
            return false;
        }
        let base =
            || structures::wall(self.host, self.index).is_some_and(|wall| wall.north == self.north);
        match self.shape {
            Shape::Removed => base(),
            Shape::Wall { level, health } => {
                let (min, start) = match level {
                    0 => (2, 50),
                    1 => (2, 450),
                    2 => (4, 550),
                    3 => (6, 650),
                    _ => return false,
                };
                self.index == 1
                    && (min..=10).any(|skill| health == start + 20 * skill)
                    && (base() || structures::only_floor(self.host))
                    && [self.host, self.opposite()].into_iter().all(|square| {
                        terrain::tile(square).is_some_and(|t| {
                            t.floor
                                && !t.water
                                && !t.solid
                                && !t.solid_trans
                                && !t.tree
                                && t.stairs.is_none()
                        })
                    })
            }
            Shape::Boards { opposite, planks } => {
                let n = planks.iter().take_while(|&&v| v > 0).count();
                n > 0
                    && planks.into_iter().skip(n).all(|v| v == 0)
                    && planks
                        .into_iter()
                        .take(n)
                        .all(|v| PLANK_HEALTH.contains(&v))
                    && opening(self.host, self.index) == Some(self.opposite())
                    && if opposite {
                        structures::only_floor(self.square())
                    } else {
                        structures::count(self.host).map(i16::from) == self.ordinal()
                    }
            }
        }
    }

    /// Applies this validated delta to the current `surface` at the host. See [Record].
    ///
    /// The caller starts with pristine terrain and committed door and window flags.
    /// A frame remains hoppable. A barricade blocks even a broken opening.
    pub fn apply(self, surface: &mut Surface) {
        let edge = if self.north { NORTH } else { WEST };
        match self.shape {
            Shape::Boards { .. } => {
                surface.barriers.walk |= edge;
                surface.barriers.reach |= edge;
            }
            Shape::Removed | Shape::Wall { .. } => {
                let t = &mut surface.tile;
                // Both supported origins are already validated. A bare floor
                // has no conflicting edge, so movement needs no new index lookup.
                structures::Wall { north: self.north }.remove(t);
                if let Shape::Wall { level, .. } = self.shape {
                    if self.north {
                        t.north = level != 0;
                        t.cut_north = level != 0;
                        t.hoppable_north = level == 0;
                    } else {
                        t.west = level != 0;
                        t.cut_west = level != 0;
                        t.hoppable_west = level == 0;
                    }
                }
            }
        }
    }
}

/// Fresh plank strength by Woodwork level, from zero to ten. See [Record].
pub const PLANK_HEALTH: [i16; 11] = [
    1000, 1000, 1100, 1140, 1180, 1220, 1260, 1300, 1340, 1400, 1500,
];

/// Resolves the other side for a supported opening at `host` and `index`.
///
/// Returns nothing for grouped doors, uncertain glass and protected edges.
/// See [Record] for the ownership convention.
pub fn opening(host: [i32; 3], index: i16) -> Option<[i32; 3]> {
    if let Some(door) = single_door(host, index) {
        return door.health.map(|_| door.edge.opposite);
    }
    if let Some(window) = window_placement(host, index) {
        return matches!(
            window.condition,
            WindowCondition::Intact | WindowCondition::Shattered | WindowCondition::Removed
        )
        .then_some(window.landing.opposite);
    }
    pane(host, index).map(|p| p.opposite)
}

#[cfg(test)]
#[path = "../../tests/unit/geometry/edits.rs"]
mod tests;
