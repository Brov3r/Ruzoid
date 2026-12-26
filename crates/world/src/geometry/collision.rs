//! Continuous checks for walking and interaction in Build 42.23.0.
//!
//! The caller supplies committed state by integer XYZ address. A returned
//! [Surface] combines a base [Tile] with current furniture and [Barriers].
//! Unknown crossed squares are impassable. There is no I/O or allocation.
//!
//! # Examples
//!
//! ```
//! use world::geometry::{collision::{walk, reach, Surface, Barriers, WEST}, terrain::Tile};
//! let map = |[x, _, _]: [i32; 3]| Some(Surface {
//!     tile: Tile { floor: true, ..Tile::default() },
//!     barriers: if x == 8 { Barriers { walk: WEST, reach: 0 } } else { Barriers::default() },
//! });
//! let from = [7.5, 1.5, 0.0];
//! let to = [8.5, 1.5, 0.0];
//! assert!(!walk(from, to, map));
//! assert!(reach(from, to, map));
//! ```

use super::terrain::{Stairs, Tile};

/// Edge on the smaller X side of the owning square. See [Barriers].
pub const WEST: u8 = 1;
/// Edge on the smaller Y side of the owning square. See [Barriers].
pub const NORTH: u8 = 2;

/// Live object restrictions on a square. See the [module example](crate::geometry::collision).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Barriers {
    /// Blocked walking edges, a combination of [WEST] and [NORTH].
    pub walk: u8,
    /// Blocked interaction edges, a combination of [WEST] and [NORTH].
    pub reach: u8,
}

/// Current physical properties of a square. See the [module example](crate::geometry::collision).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Surface {
    /// Effective terrain including the current position of movable solids.
    pub tile: Tile,
    /// Committed restrictions of doors and panes on the square.
    pub barriers: Barriers,
}

/// One horizontal map address and signed level.
type Square = [i32; 3];
/// Coordinates in world tiles with extra precision for crossing times.
type Point = [f64; 2];

/// Tests the path from `from` to `to` for ordinary walking, in world tiles.
///
/// `load` resolves a square by XYZ, returning nothing for unknown geometry.
/// Stops on the first obstruction. Only integer levels and travel within
/// the [simulation](crate::simulation) ceiling are supported. Movement
/// credit and vehicle occupancy are checked by the owner separately.
/// See the [module example](crate::geometry::collision).
pub fn walk(from: [f32; 3], to: [f32; 3], load: impl FnMut(Square) -> Option<Surface>) -> bool {
    trace(from, to, true, load).is_some()
}

/// Checks intervening edges from `from` to `to` on one level, in tiles.
///
/// `load` supplies the same geometry as [walk]. Both orthogonal paths around
/// an adjacent diagonal must be accessible. The caller checks distance for
/// the particular interaction, e.g. one tile per axis for a container.
/// The target may be solid. See the [module example](crate::geometry::collision).
pub fn reach(from: [f32; 3], to: [f32; 3], load: impl FnMut(Square) -> Option<Surface>) -> bool {
    trace(from, to, false, load).is_some()
}

/// Converts a checked world `position` into its owning tile, rejecting fractional levels.
fn square(position: [f32; 3]) -> Option<Square> {
    if !crate::simulation::valid_position(position) || position[2].fract() != 0.0 {
        return None;
    }
    // Every floored input is now an exact integer between -32 and 65535.
    Some(position.map(|v| v.floor() as i32))
}

/// Walks the grid between `from` and `to`, using `load` for each required address.
///
/// `walking` enables floor transitions and footprint checks. Failure to
/// resolve an intermediate tile or cross an edge stops the traversal.
fn trace(
    from: [f32; 3],
    to: [f32; 3],
    walking: bool,
    mut load: impl FnMut(Square) -> Option<Surface>,
) -> Option<()> {
    let mut at = square(from)?;
    let goal = square(to)?;
    let start = [from[0], from[1]].map(f64::from);
    let delta = [f64::from(to[0]) - start[0], f64::from(to[1]) - start[1]];
    let dz = goal[2] - at[2];
    if dz.abs() > i32::from(walking) || delta[0].hypot(delta[1]) > crate::simulation::MAX_DISTANCE {
        return None;
    }
    let mut here = load(at)?;
    let adjacent = !walking && (at[0] - goal[0]).abs() == 1 && (at[1] - goal[1]).abs() == 1;
    let mut previous = 0.;
    loop {
        // Recompute from the original sample. Accumulating fractional steps
        // would turn an exact corner into two separate crossings.
        let times = [0, 1].map(|i| {
            if at[i] == goal[i] {
                return f64::INFINITY;
            }
            let edge = at[i] + i32::from(delta[i] > 0.);
            (f64::from(edge) - start[i]) / delta[i]
        });
        let next = times[0].min(times[1]).min(1.);
        if walking {
            if !here.tile.floor || here.tile.water {
                return None;
            }
            let point = |time: f64| [start[0] + delta[0] * time, start[1] + delta[1] * time];
            if clipped(at, point(previous), point(next), &mut load) {
                return None;
            }
        }
        if at[0] == goal[0] && at[1] == goal[1] {
            return (at[2] == goal[2]).then_some(());
        }
        let dx = if adjacent || times[0] <= times[1] {
            (goal[0] - at[0]).signum()
        } else {
            0
        };
        let dy = if adjacent || times[1] <= times[0] {
            (goal[1] - at[1]).signum()
        } else {
            0
        };
        let dest = [at[0] + dx, at[1] + dy, at[2]];
        let step = |src, p, d, lookup: &mut _| cross(src, p, d, goal[2], walking, lookup);
        (at, here) = if dx != 0 && dy != 0 {
            let (x, sx) = step(at, here, [dest[0], at[1], at[2]], &mut load)?;
            let (y, sy) = step(at, here, [at[0], dest[1], at[2]], &mut load)?;
            if walking
                && (!sx.tile.floor
                    || !sy.tile.floor
                    || sx.tile.water
                    || sy.tile.water
                    || sx.tile.solid
                    || sy.tile.solid)
            {
                return None;
            }
            let first = step(x, sx, [dest[0], dest[1], x[2]], &mut load)?;
            let second = step(y, sy, [dest[0], dest[1], y[2]], &mut load)?;
            if first.0 != second.0 {
                return None;
            }
            first
        } else {
            step(at, here, dest, &mut load)?
        };
        previous = next;
    }
}

/// Tries one cardinal crossing from `at` on `here` to `dest`.
///
/// `goal_z` permits a descent only onto an appropriately facing top step.
/// `walking` selects the physical or interaction edges resolved by `load`.
fn cross(
    at: Square,
    here: Surface,
    mut dest: Square,
    goal_z: i32,
    walking: bool,
    load: &mut impl FnMut(Square) -> Option<Surface>,
) -> Option<(Square, Surface)> {
    let north = dest[1] != at[1];
    let edge = if north { NORTH } else { WEST };
    let negative = dest[0] < at[0] || dest[1] < at[1];
    let top = Some(Stairs { north, step: 2 });
    let ascending = negative && here.tile.stairs == top;
    if ascending {
        if !walking || goal_z <= at[2] || !opening([at[0], at[1], at[2] + 1], north, load) {
            return None;
        }
        dest[2] += 1;
    } else if walking && !negative && goal_z < at[2] {
        let below = [dest[0], dest[1], dest[2] - 1];
        if let Some(step) = load(below)
            && step.tile.stairs == top
            && opening(dest, north, load)
        {
            dest = below;
        }
    }
    let other = load(dest)?;
    let owner = if negative { here } else { other };
    let tile = owner.tile;
    if !walking {
        let blocked = if north {
            tile.cut_north || tile.north
        } else {
            tile.cut_west || tile.west
        };
        return (!blocked && owner.barriers.reach & edge == 0).then_some((dest, other));
    }
    let stairs = here.tile.stairs;
    let next = other.tile.stairs;
    if at[2] == dest[2]
        && (stairs != next
            && (stairs.is_some_and(|s| s.north != north) || next.is_some_and(|s| s.north != north))
            || !negative && next == top)
    {
        return None;
    }
    if owner.barriers.walk & edge != 0 || fixed(tile, north) && dest[2] == at[2] {
        return None;
    }
    Some((dest, other))
}

/// Checks the stairwell `above` a top step with orientation `north` via `load`.
///
/// A stacked top step is a continuation. A full intervening floor prevents
/// both ascent and descent even if there is another flight directly below.
fn opening(above: Square, north: bool, load: &mut impl FnMut(Square) -> Option<Surface>) -> bool {
    load(above).is_some_and(|s| !s.tile.floor || s.tile.stairs == Some(Stairs { north, step: 2 }))
}

/// Checks the fixed walking edge on `tile` specified by `north`, west otherwise.
fn fixed(tile: Tile, north: bool) -> bool {
    if north {
        tile.north || tile.window_north || tile.hoppable_north
    } else {
        tile.west || tile.window_west || tile.hoppable_west
    }
}

/// Tests the transparent-solid exception on `tile` at `[x, y, z]`, using `load` for far edges.
fn against_opening(
    [x, y, z]: Square,
    tile: Tile,
    load: &mut impl FnMut(Square) -> Option<Surface>,
) -> bool {
    tile.window_west
        || tile.window_north
        || tile.hoppable_west
        || tile.hoppable_north
        || load([x + 1, y, z]).is_some_and(|s| s.tile.window_west || s.tile.hoppable_west)
        || load([x, y + 1, z]).is_some_and(|s| s.tile.window_north || s.tile.hoppable_north)
}

/// Intersects the portion `a` to `b` of a step in `center` with local obstacles.
///
/// `load` resolves at most the surrounding ring and opening neighbors.
/// Missing squares off the actual path cannot supply imaginary obstacles.
fn clipped(
    [cx, cy, z]: Square,
    a: Point,
    b: Point,
    load: &mut impl FnMut(Square) -> Option<Surface>,
) -> bool {
    for x in cx - 1..=cx + 1 {
        for y in cy - 1..=cy + 1 {
            let origin = [f64::from(x), f64::from(y)];
            let local = |[u, v]: Point| [u - origin[0], v - origin[1]];
            let (p, q) = (local(a), local(b));
            if (0..2).any(|axis| p[axis].max(q[axis]) < -0.3 || p[axis].min(q[axis]) > 1.3) {
                continue;
            }
            let address = [x, y, z];
            let Some(Surface { tile, barriers }) = load(address) else {
                continue;
            };
            if (tile.solid
                || tile.water
                || tile.solid_trans && !against_opening(address, tile, load))
                && intersects(p, q, [1., 1.])
            {
                return true;
            }
            for north in [false, true] {
                let edge = if north { NORTH } else { WEST };
                let side = tile.stairs.is_some_and(|s| s.north != north);
                let top = tile.stairs == Some(Stairs { north, step: 2 });
                let size = if north { [1., 0.] } else { [0., 1.] };
                if (barriers.walk & edge != 0 || fixed(tile, north) && !top)
                    && intersects(p, q, size)
                {
                    return true;
                }
                if side {
                    let neighbor = if north { [x, y + 1, z] } else { [x + 1, y, z] };
                    let adjacent = if north { [x, y - 1, z] } else { [x - 1, y, z] };
                    if intersects(p, q, size)
                        && load(adjacent).and_then(|s| s.tile.stairs) != tile.stairs
                    {
                        return true;
                    }
                    let far = |[u, v]: Point| if north { [u, v - 1.] } else { [u - 1., v] };
                    if intersects(far(p), far(q), size)
                        && load(neighbor).and_then(|s| s.tile.stairs) != tile.stairs
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Clips a segment `a` to `b` against a beveled obstacle of `size` at local zero.
///
/// The four slab axes form an octagon. Shrink the client radius by two
/// thousandths of a tile for floating point contact at map coordinates.
/// Starting inside is possible after a state change. Permit retreat through
/// a nearest face, while [cross] still enforces the actual grid boundary.
fn intersects(a: Point, b: Point, [w, h]: Point) -> bool {
    let r = 0.3 - 0.002;
    let diagonal = 2. * r - 0.198;
    let (mut enter, mut exit) = (0_f64, 1_f64);
    let (mut nearest, mut retreat) = (f64::INFINITY, false);
    for (p, q, min, max) in [
        (a[0], b[0], -r, w + r),
        (a[1], b[1], -r, h + r),
        (a[0] + a[1], b[0] + b[1], -diagonal, w + h + diagonal),
        (a[0] - a[1], b[0] - b[1], -h - diagonal, w + diagonal),
    ] {
        if p.max(q) <= min || p.min(q) >= max {
            return false;
        }
        let d = q - p;
        if d != 0. {
            let t = (min - p) / d;
            let u = (max - p) / d;
            enter = enter.max(t.min(u));
            exit = exit.min(t.max(u));
            if enter >= exit {
                return false;
            }
        }
        for (depth, out) in [(p - min, d < 0.), (max - p, d > 0.)] {
            if depth < nearest {
                nearest = depth;
                retreat = out;
            } else if depth == nearest {
                retreat |= out;
            }
        }
    }
    nearest < 0. || !retreat
}

#[cfg(test)]
#[path = "../../tests/unit/geometry/collision.rs"]
mod tests;
