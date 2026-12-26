//! Ground footprints of the active car, parked wrecks and solid map objects.
//!
//! Project into double precision before subtracting far-away map coordinates.
//! A single timestamp has at most 18 tiles of translation and 1.75 radians
//! of yaw. Both the nearby chunk search and turn subdivision are bounded.

use super::{CarNormal, HALF_LENGTH, HALF_WIDTH, valid_position};
use crate::{
    geometry::{
        collision::{NORTH, Surface, WEST},
        terrain,
    },
    vehicles::{Fleet, Vehicle, Wreck},
};

/// Upper bound in tiles on the corner radius of every supported body,
/// including the extra walking clearance on both horizontal axes.
const RADIUS: i32 = 3;

/// Maximum number of binary angle splits per moving rectangle.
const SPLITS: u8 = 8;

/// Horizontal map coordinates or a displacement, measured in tiles.
type Point = [f64; 2];

/// Returns the vector from `b` to `a`.
fn difference(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

/// Returns the signed projection of `p` on unit vector `axis`.
fn dot(p: Point, axis: Point) -> f64 {
    p[0] * axis[0] + p[1] * axis[1]
}

/// Intersects `interval` with the times `origin + delta * time` is inside `±radius`.
///
/// Boundaries are open so motion parallel to a merely touching side remains legal.
fn clip(interval: &mut [f64; 2], origin: f64, delta: f64, radius: f64) -> bool {
    if delta == 0. {
        return origin.abs() < radius;
    }
    let a = (-radius - origin) / delta;
    let b = (radius - origin) / delta;
    interval[0] = interval[0].max(a.min(b));
    interval[1] = interval[1].min(a.max(b));
    interval[0] < interval[1]
}

/// A horizontal oriented rectangle, segment or point.
#[derive(Clone, Copy)]
struct Body {
    /// World coordinates of the center.
    center: Point,
    /// Unit longitudinal vector.
    forward: Point,
    /// Half-width and half-length on the local axes.
    half: Point,
}

/// Ground rectangles and separating axes independent of the wire model.
impl Body {
    /// Constructs the ground rectangle for the current authorized `car`.
    fn sedan(car: CarNormal) -> Self {
        let [x, y] = car.forward.map(f64::from);
        let length = x.hypot(y);
        Self {
            center: car.origin.map(f64::from),
            forward: [x / length, y / length],
            half: [HALF_WIDTH, HALF_LENGTH].map(f64::from),
        }
    }

    /// Resolves the measured half-extents for the declared `vehicle` and `wreck`.
    ///
    /// A model without verified horizontal dimensions grants no geometry.
    fn wreck(vehicle: &Vehicle, wreck: &Wreck) -> Option<Self> {
        let half = match vehicle.model() {
            "SUVBurnt" => [0.820001, 1.989988],
            "PickUpVanBurnt" => [0.740012, 1.989988],
            "PickupSpecialBurnt" => [0.730002, 1.989988],
            "CarNormalBurnt" => [0.730002, 2.370004],
            _ => return None,
        };
        let [qy, qw] = wreck.rotation.map(f64::from);
        let norm = qy * qy + qw * qw;
        let [x, y, _] = vehicle.position();
        Some(Self {
            center: [x, y].map(f64::from),
            forward: [2. * qy * qw / norm, (qw * qw - qy * qy) / norm],
            half,
        })
    }

    /// Returns the lateral unit vector perpendicular to the forward axis.
    fn side(self) -> Point {
        [self.forward[1], -self.forward[0]]
    }

    /// Returns the half-length of the shadow projected onto `axis`.
    fn radius(self, axis: Point) -> f64 {
        self.half[0] * dot(self.side(), axis).abs() + self.half[1] * dot(self.forward, axis).abs()
    }

    /// Checks a complete walking segment against the client clearance on the ground.
    ///
    /// The caller validates both positions. A player caught inside after a pose
    /// update may leave toward a nearest side, never cross through the middle.
    fn blocks_step(self, from: [f32; 3], to: [f32; 3], garage: bool) -> bool {
        let [x, y, z] = from.map(f64::from);
        let [u, v, w] = to.map(f64::from);
        let start = difference([x, y], self.center);
        let delta = [u - x, v - y];
        let [left, forward] = [self.side(), self.forward];
        let offset = [dot(start, left), dot(start, forward)];
        let travel = [dot(delta, left), dot(delta, forward)];
        let clearance = if garage { -0.15 } else { 0.15 };
        let [width, length] = self.half.map(|size| size + clearance);
        let mut time = [0., 1.];
        if z != w && !clip(&mut time, z - 0.5, w - z, 0.5) {
            // A basement stair can reach level zero exactly at the endpoint.
            // Its landing belongs to the ground even with no positive time there.
            return w == 0.
                && (offset[0] + travel[0]).abs() < width
                && (offset[1] + travel[1]).abs() < length;
        }
        let depth = [width - offset[0].abs(), length - offset[1].abs()];
        if z.floor() == 0. && depth.iter().all(|d| *d > 0.) {
            let escaping = |axis: usize| {
                depth[axis] <= depth[1 - axis]
                    && travel[axis] != 0.
                    && offset[axis] * travel[axis] >= 0.
            };
            return !(escaping(0) || escaping(1));
        }
        clip(&mut time, offset[0], travel[0], width)
            && clip(&mut time, offset[1], travel[1], length)
    }

    /// Checks the entire translation to `end` with constant heading against `other`.
    ///
    /// All four separating axes must overlap at the same time. This also
    /// covers a wall represented by a segment or a zero-width post.
    fn translated(self, end: Point, other: Self) -> bool {
        let mut time = [0., 1.];
        let start = difference(self.center, other.center);
        let delta = difference(end, self.center);
        [self.forward, self.side(), other.forward, other.side()]
            .into_iter()
            .all(|axis| {
                clip(
                    &mut time,
                    dot(start, axis),
                    dot(delta, axis),
                    self.radius(axis) + other.radius(axis),
                )
            })
    }

    /// Tests the shorter rotation and linear travel to `end` against `other`.
    ///
    /// Each half-turn changes the projected half-width by at most the
    /// half-length times the sine of that angle, and vice versa. A smaller
    /// rectangle lies inside every intermediate orientation. A larger one
    /// encloses them all. Subdivide only the unresolved cases. At the limit
    /// require actual midpoint overlap to avoid falsely blocking a near miss.
    fn turning(self, end: Self, other: Self, remaining: u8) -> bool {
        if self.forward == end.forward {
            return self.translated(end.center, other);
        }
        let [x, y] = self.forward;
        let x = x + end.forward[0];
        let y = y + end.forward[1];
        let length = x.hypot(y);
        let forward = [x / length, y / length];
        let sine = dot(self.side(), forward).abs();
        let [a, b] = self.half;
        let outer = Self {
            forward,
            half: [a + b * sine, b + a * sine],
            ..self
        };
        if !outer.translated(end.center, other) {
            return false;
        }
        let inner = Self {
            forward,
            half: [a - b * sine, b - a * sine],
            ..self
        };
        if inner.half[0] > 0. && inner.translated(end.center, other) {
            return true;
        }
        let center = [
            (self.center[0] + end.center[0]) * 0.5,
            (self.center[1] + end.center[1]) * 0.5,
        ];
        let mid = Self {
            center,
            forward,
            ..self
        };
        mid.translated(center, other)
            || (remaining > 0
                && (self.turning(mid, other, remaining - 1)
                    || mid.turning(end, other, remaining - 1)))
    }
}

/// Endpoints of one authorized ground move.
struct Sweep {
    /// Last accepted pose.
    from: Body,
    /// Proposed replacement.
    to: Body,
}

/// Swept intersections for live vehicles, squares and individual edges.
impl Sweep {
    /// Tests `fixed` against the proposed move, allowing escape from an existing overlap.
    fn hits(&self, fixed: Body) -> bool {
        if self.from.translated(self.from.center, fixed) {
            // A legacy save or a newly closed door may already overlap the
            // car. Permit translation away on the same side, without a turn.
            if self.from.forward != self.to.forward {
                return true;
            }
            let before = difference(self.from.center, fixed.center);
            let shift = difference(self.to.center, self.from.center);
            let mut nearest = f64::INFINITY;
            let mut retreating = false;
            for axis in [
                self.from.forward,
                self.from.side(),
                fixed.forward,
                fixed.side(),
            ] {
                let offset = dot(before, axis);
                let depth = self.from.radius(axis) + fixed.radius(axis) - offset.abs();
                if depth < nearest {
                    nearest = depth;
                    retreating = false;
                }
                if depth == nearest && offset * dot(shift, axis) >= 0. {
                    retreating = true;
                }
            }
            return !retreating;
        }
        self.to.translated(self.to.center, fixed) || self.from.turning(self.to, fixed, SPLITS)
    }

    /// Checks the surface of tile `square` supplied by the live map owner.
    ///
    /// Missing geometry blocks the footprint only when it intersects that
    /// tile. Edge segments are independent from the adjacent walkable area.
    fn blocked(&self, square: [i32; 3], surface: Option<Surface>) -> bool {
        let [x, y, _] = square.map(f64::from);
        let ground = Body {
            center: [x + 0.5, y + 0.5],
            forward: [0., 1.],
            half: [0.5, 0.5],
        };
        let Some(Surface { tile, barriers }) = surface else {
            return self.hits(ground);
        };
        if !tile.floor || tile.water || tile.solid || tile.solid_trans || tile.stairs.is_some() {
            return self.hits(ground);
        }
        let west = tile.west || tile.window_west || tile.hoppable_west || barriers.walk & WEST != 0;
        let north =
            tile.north || tile.window_north || tile.hoppable_north || barriers.walk & NORTH != 0;
        (west
            && self.hits(Body {
                center: [x, y + 0.5],
                half: [0., 0.5],
                ..ground
            }))
            || (north
                && self.hits(Body {
                    center: [x + 0.5, y],
                    half: [0.5, 0.],
                    ..ground
                }))
            || (tile.tree
                && self.hits(Body {
                    half: [0., 0.],
                    ..ground
                }))
    }
}

/// Returns integral tiles for validated coordinates in the 16-bit map domain.
///
/// All inputs are finite and nonnegative. Flooring before conversion leaves
/// an exact integer representable by i32, including at the upper map edge.
fn tiles(point: Point) -> [i32; 2] {
    point.map(|v| v.floor() as i32)
}

/// Tests only nearby restored wrecks in the existing chunk index.
impl Fleet {
    /// Looks for any wreck within `margin` tiles of the `from` to `to` bounds
    /// for which `blocked` detects an obstruction.
    fn wreck_collision(
        &self,
        from: Point,
        to: Point,
        margin: i32,
        mut blocked: impl FnMut(Body) -> bool,
    ) -> bool {
        if !self.has_wrecks() {
            return false;
        }
        let [x, y] = tiles(from);
        let [u, v] = tiles(to);
        let chunks = |a: i32, b: i32| (a.min(b) - margin).max(0) / 8..=(a.max(b) + margin) / 8;
        chunks(x, u).any(|cx| {
            chunks(y, v).any(|cy| {
                self.wrecks_at([cx, cy])
                    .any(|(_, v, w)| Body::wreck(v, w).is_none_or(&mut blocked))
            })
        })
    }

    /// Checks a walking segment from `from` to `to` against the active `sedan` and wrecks.
    ///
    /// Call after the normal walking budget check. Invalid coordinates or
    /// segments longer than the 30-tile movement budget are blocked.
    /// See the [placement example](crate::vehicles::geometry).
    pub fn blocks_step(&self, sedan: Option<CarNormal>, from: [f32; 3], to: [f32; 3]) -> bool {
        if !valid_position(from) || !valid_position(to) {
            return true;
        }
        let a = [from[0], from[1]].map(f64::from);
        let b = [to[0], to[1]].map(f64::from);
        let delta = difference(a, b);
        if dot(delta, delta) > crate::simulation::MAX_DISTANCE.powi(2) {
            return true;
        }
        if from == to || from[2].max(to[2]) < 0. || from[2].min(to[2]) >= 1. {
            return false;
        }
        let blocked = |body: Body| {
            if (0..2).any(|i| {
                body.center[i] < a[i].min(b[i]) - f64::from(RADIUS)
                    || body.center[i] > a[i].max(b[i]) + f64::from(RADIUS)
            }) {
                return false;
            }
            let [x, y] = tiles(body.center);
            let garage = terrain::tile([x, y, 0]).is_none_or(|t| t.vehicle_garage);
            body.blocks_step(from, to, garage)
        };
        sedan.is_some_and(|car| blocked(Body::sedan(car)))
            || self.wreck_collision(a, b, RADIUS, blocked)
    }

    /// Tests a ground move from `from` to `to` against wrecks and the current `surface`.
    ///
    /// Call after [crate::vehicles::driving::Drive::propose]. Missing terrain
    /// is impassable. The bounded callback resolves only candidate tiles and
    /// must include committed changes to doors, windows and movable furniture.
    /// See the [placement example](crate::vehicles::geometry).
    pub fn blocks_drive(
        &self,
        from: CarNormal,
        to: CarNormal,
        mut surface: impl FnMut([i32; 3]) -> Option<Surface>,
    ) -> bool {
        let sweep = Sweep {
            from: Body::sedan(from),
            to: Body::sedan(to),
        };
        let [a, b] = [sweep.from.center, sweep.to.center];
        let delta = difference(a, b);
        if dot(delta, delta) > 18.001 * 18.001 || dot(sweep.from.forward, sweep.to.forward) < -0.18
        {
            return true;
        }
        if a == b && sweep.from.forward == sweep.to.forward {
            return false;
        }
        if self.wreck_collision(a, b, 2 * RADIUS, |wreck| sweep.hits(wreck)) {
            return true;
        }
        let [x, y] = tiles(a);
        let [u, v] = tiles(b);
        let span = |a: i32, b: i32| a.min(b) - RADIUS..=a.max(b) + RADIUS;
        span(x, u).any(|x| {
            span(y, v).any(|y| {
                let square = [x, y, 0];
                sweep.blocked(square, surface(square))
            })
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/vehicles/geometry/collision.rs"]
mod tests;
