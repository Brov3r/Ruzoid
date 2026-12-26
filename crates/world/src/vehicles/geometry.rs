//! Horizontal geometry for stock Build 42.23.0 `Base.CarNormal`.
//!
//! Measurements are in world tiles after model scaling. All projected
//! positions use floor zero. Door locks, installed parts, seat occupancy
//! and other obstacles remain the caller's responsibility.
//!
//! # Examples
//!
//! ```
//! use world::vehicles::geometry::{CarNormal, MULDRAUGH_POSITION, MULDRAUGH_ROTATION};
//! let car = CarNormal::new(MULDRAUGH_POSITION, MULDRAUGH_ROTATION).ok_or("invalid pose")?;
//! let driver = car.seat(0).ok_or("missing driver")?;
//! assert_eq!(driver.door, "DoorFrontLeft");
//! assert!(car.contains(driver.inside));
//! assert!(car.in_area(0, driver.exit));
//! assert!(!car.contains(driver.outside));
//! assert!(CarNormal::can_switch(2, 0));
//! # Ok::<(), &'static str>(())
//! ```

use crate::simulation::valid_position;
use std::f32::consts::FRAC_1_SQRT_2;

mod collision;

/// Selects a verified road site for a configured primary spawn.
pub use super::parking::parking_near;

/// Ground-level center of a checked road space by the starting house.
///
/// See the [placement example](crate::vehicles::geometry).
pub const MULDRAUGH_POSITION: [f32; 3] = include!(concat!(env!("OUT_DIR"), "/initial_parking.rs"));

/// West-facing XYZW rotation for [MULDRAUGH_POSITION], driver toward the house.
pub const MULDRAUGH_ROTATION: [f32; 4] = [0.0, -FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2];

/// Half the lateral extent of the level vehicle, in tiles.
const HALF_WIDTH: f32 = 0.809_991;
/// Half the longitudinal extent of the level vehicle, in tiles.
const HALF_LENGTH: f32 = 2.370_004;
/// Absolute lateral distance from the center line to each door area center.
const DOOR_CENTER: f32 = 1.239_966;
/// Half the side length of each square interaction area, in tiles.
const HALF_AREA: f32 = 0.429_975;

/// Passenger, seat part and door names in model declaration order.
const SEATS: [(&str, &str, &str); 4] = [
    ("FrontLeft", "SeatFrontLeft", "DoorFrontLeft"),
    ("FrontRight", "SeatFrontRight", "DoorFrontRight"),
    ("RearLeft", "SeatRearLeft", "DoorRearLeft"),
    ("RearRight", "SeatRearRight", "DoorRearRight"),
];

/// A resolved passenger slot and its absolute tile positions for one pose.
///
/// Obtain a new value from [CarNormal::seat] after each pose change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    /// Local passenger name for the fleet's occupancy map.
    pub name: &'static str,
    /// Seat part, also the script name of the interaction area.
    pub part: &'static str,
    /// Installed door part to check for access on this side.
    pub door: &'static str,
    /// Occupied position after entry finishes or the passenger changes places.
    pub inside: [f32; 3],
    /// Initial seated position used for the exterior proximity check.
    pub outside: [f32; 3],
    /// Adjusted target for approaching on foot and landing after detachment.
    pub exit: [f32; 3],
    /// Door interaction area center before the approach adjustment.
    pub center: [f32; 3],
}

/// Ground-level vehicle extents and a horizontal basis for one valid pose.
///
/// See the [placement example](crate::vehicles::geometry). This rectangle
/// describes the model's extents, independent of its detailed physics shapes.
#[derive(Debug, Clone, Copy)]
pub struct CarNormal {
    /// Absolute map X and Y in tiles.
    origin: [f32; 2],
    /// Unit world direction of the local positive longitudinal axis.
    forward: [f32; 2],
}

/// Projects seat and door positions without allocating or querying world storage.
impl CarNormal {
    /// Resolves `position` in tile XYZ and a horizontal XYZW `rotation`.
    ///
    /// Rejects nonzero floor, roll or pitch components, nonfinite values,
    /// squared quaternion length outside 1 ± 0.00001 and poses whose full
    /// rectangular access envelope would leave the world. The resulting
    /// direction is normalized. See the [example](crate::vehicles::geometry).
    pub fn new(position: [f32; 3], rotation: [f32; 4]) -> Option<Self> {
        let [x, y, z] = position;
        let [qx, qy, qz, qw] = rotation;
        let length = qy * qy + qw * qw;
        if z != 0.0 || qx != 0.0 || qz != 0.0 || !(0.999_99..=1.000_01).contains(&length) {
            return None;
        }
        let sin = 2.0 * qy * qw / length;
        let cos = (qw * qw - qy * qy) / length;
        let side = DOOR_CENTER + HALF_AREA;
        let dx = cos.abs() * side + sin.abs() * HALF_LENGTH;
        let dy = sin.abs() * side + cos.abs() * HALF_LENGTH;
        if !valid_position([x - dx, y - dy, z]) || !valid_position([x + dx, y + dy, z]) {
            return None;
        }
        Some(Self {
            origin: [x, y],
            forward: [sin, cos],
        })
    }

    /// Converts signed `left` and `forward` displacements in tiles into a ground position.
    fn project(&self, left: f32, forward: f32) -> [f32; 3] {
        let [x, y] = self.origin;
        let [sin, cos] = self.forward;
        [
            x + (cos * left + sin * forward),
            y + (cos * forward - sin * left),
            0.0,
        ]
    }

    /// Returns signed lateral and forward offsets from `center` to `actor`.
    ///
    /// An invalid position or an actor on a different floor yields no offsets.
    fn offsets(&self, center: [f32; 2], actor: [f32; 3]) -> Option<[f32; 2]> {
        if !valid_position(actor) || actor[2].floor() != 0.0 {
            return None;
        }
        let [x, y, _] = actor;
        let [cx, cy] = center;
        let [sin, cos] = self.forward;
        let (dx, dy) = (x - cx, y - cy);
        Some([cos * dx - sin * dy, sin * dx + cos * dy])
    }

    /// Resolves passenger `ordinal` in declaration order, or none outside 0–3.
    ///
    /// Positive lateral offsets face the left doors. The detached approach
    /// target moves inward by 30% of the full area width. See [Seat].
    pub fn seat(&self, ordinal: u8) -> Option<Seat> {
        let &(name, part, door) = SEATS.get(usize::from(ordinal))?;
        let sign = if ordinal & 1 == 0 { 1.0 } else { -1.0 };
        let (row, approach) = if ordinal < 2 {
            (0.159_978, 0.220_038)
        } else {
            (-0.590_044, -0.610_064)
        };
        Some(Seat {
            name,
            part,
            door,
            inside: self.project(sign * 0.319_956, row),
            outside: self.project(sign * 1.130_038, approach),
            exit: self.project(sign * (DOOR_CENTER - 0.6 * HALF_AREA), approach),
            center: self.project(sign * DOOR_CENTER, approach),
        })
    }

    /// Checks the door area of passenger `ordinal` against world tile position `actor`.
    ///
    /// Local lower edges are inclusive and upper edges exclusive. Returns
    /// false for an unknown seat or invalid actor. This narrower area test
    /// is distinct from the two-tile distance check against [Seat::outside].
    pub fn in_area(&self, ordinal: u8, actor: [f32; 3]) -> bool {
        let Some(seat) = self.seat(ordinal) else {
            return false;
        };
        let [x, y, _] = seat.center;
        self.offsets([x, y], actor).is_some_and(|offsets| {
            offsets
                .into_iter()
                .all(|v| (-HALF_AREA..HALF_AREA).contains(&v))
        })
    }

    /// Checks the hood when `front` is true or the trunk otherwise for `actor`.
    ///
    /// The script's scaled Engine and TruckBed areas allow half a tile for
    /// movement sampling on the ground floor. See the [placement example](crate::vehicles::geometry).
    pub fn at_panel(&self, front: bool, actor: [f32; 3]) -> bool {
        let Some([lateral, longitudinal]) = self.offsets(self.origin, actor) else {
            return false;
        };
        let center = Self::panel_axis(front);
        lateral.abs() <= 0.8901 * 1.82 / 2. + 0.5
            && (longitudinal - center).abs() <= 0.4725 * 1.82 / 2. + 0.5
    }

    /// Returns the longitudinal offset to the `front` or rear service area.
    fn panel_axis(front: bool) -> f32 {
        if front { 1.5385 * 1.82 } else { -1.5385 * 1.82 }
    }

    /// Returns the center of the hood (`front`) or trunk area in world tiles.
    ///
    /// This point is the destination of an on-foot reach check. The caller
    /// separately verifies [Self::at_panel] and the current lock state.
    /// See the [placement example](crate::vehicles::geometry).
    pub fn panel_center(&self, front: bool) -> [f32; 3] {
        self.project(0., Self::panel_axis(front))
    }

    /// Tests whether world position `actor` lies within the vehicle extents.
    ///
    /// Includes the rectangle boundary and excludes other floors and invalid
    /// coordinates. See the [placement example](crate::vehicles::geometry).
    pub fn contains(&self, actor: [f32; 3]) -> bool {
        self.offsets(self.origin, actor)
            .is_some_and(|[left, forward]| left.abs() <= HALF_WIDTH && forward.abs() <= HALF_LENGTH)
    }

    /// Returns whether the script permits a direct transition from `from` to `to`.
    ///
    /// Each distinct pair among the four passenger ordinals is connected.
    /// The caller checks the actual occupants and installed parts. See the
    /// [placement example](crate::vehicles::geometry).
    pub fn can_switch(from: u8, to: u8) -> bool {
        from != to && usize::from(from) < SEATS.len() && usize::from(to) < SEATS.len()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/vehicles/geometry.rs"]
mod tests;
