//! Base terrain, swept collision and object access in the Build 42.23.0 world.
//!
//! Masks encode restrictions at supported [storage] and
//! [furniture](crate::furniture) squares. They contain no terrain, sprites
//! or object lists. Address arrays are shared after [crate::storage::prepare].
//!
//! # Examples
//!
//! ```
//! use world::geometry::reachable;
//! let wardrobe = [10605, 9964, 1];
//! assert!(reachable([10605.5, 9963.5, 1.0], wardrobe));
//! assert!(!reachable([10605.5, 9965.5, 1.0], wardrobe));
//! ```

use crate::storage::{self, COUNTS, Index};

pub mod collision;
pub mod edits;
mod embedded;
mod packed;
pub mod structures;
pub mod terrain;

/// Opens the immutable terrain and structure directories before admission.
pub(crate) use embedded::prepare;

/// Validated input and output for the disposable startup map cache.
pub use embedded::{load_cache, write_cache};

mod building_doors;
/// Checks original door geometry, adjacent rooms and complete multipart assemblies.
pub use building_doors::{
    DoorObstacle, DoorPanel, DoubleControl, MapDoor, SingleDoor, door_obstacle, door_panel,
    double_control, double_group, garage_group, map_door, single_door,
};

mod sites;
/// Compact terrain runs and independent lighting fixtures for all verified floors.
pub use sites::{indoor_floor, table_lamps};

mod cells;
/// Complete base chunk coverage for server map readiness.
pub use cells::Coverage;

/// One byte for every slot and then every furniture site in catalog order.
///
/// The array length prevents compiling a mismatched number of records.
static MASKS: &[u8; COUNTS[0] + COUNTS[1]] = include_bytes!("../data/reach.bin");

/// Sorted ground-level window X, Y and orientation from the verified three-object prefix.
static WINDOWS: &[[u8; 5]] = include_bytes!("../data/windows.bin").as_chunks::<5>().0;

/// Additional ground-level panes with independent obstruction and rug bits.
static SIDES: &[[u8; 5]] = include_bytes!("../data/pane-sides.bin").as_chunks::<5>().0;

/// Two bits per pane in legacy and then additional address order.
static WINDOW_CONTROLS: &[u8; (WINDOWS.len() + SIDES.len()).div_ceil(4)] =
    include_bytes!("../data/window-controls.bin");

/// Room membership of the host and opposite squares of operable panes.
static WINDOW_INTERIORS: &[u8; (WINDOWS.len() + SIDES.len()).div_ceil(4)] =
    include_bytes!("../data/window-interiors.bin");

/// Disjoint permanent shopfronts and panes after a wall-mounted unit.
static FACADES: &[[u8; 5]] = include_bytes!("../data/facade-panes.bin")
    .as_chunks::<5>()
    .0;

/// Sorted ground-floor door addresses with the optional frame bit in X.
static DOORS: &[[u8; 4]] = include_bytes!("../data/doors.bin").as_chunks::<4>().0;

/// Two bits per door in address order, least significant pair first.
static DOOR_CONTROLS: &[u8; DOORS.len().div_ceil(4)] = include_bytes!("../data/door-controls.bin");

/// Big-endian X and Y, object index and appearance family, sorted by address.
static VISUALS: &[[u8; 6]] = include_bytes!("../data/visuals.bin").as_chunks::<6>().0;

/// Iterates verified single indoor plant placements at object one on level zero.
///
/// Each pair holds absolute X and Y in tiles. See [fridge_overlay] for storage.
///
/// # Examples
///
/// ```
/// assert!(world::geometry::indoor_plants().any(|xy| xy == [341, 9828]));
/// ```
pub fn indoor_plants() -> impl Iterator<Item = [i32; 2]> {
    VISUALS.iter().filter_map(|&row| {
        let [a, b, c, d, 1, 1] = row else { return None };
        Some([
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
        ])
    })
}

/// Selects an industrial fridge overlay for `count` direct primary-slot items.
///
/// Returns an empty name for an empty fridge and no name for an unsupported
/// ground address, floor or `object` index on `square`. Callers verify ownership
/// of the original object and exclude the freezer.
///
/// # Examples
///
/// ```
/// use world::geometry::fridge_overlay;
/// assert_eq!(fridge_overlay([400,9858,0], 2, 6), Some("food_01_62"));
/// assert_eq!(fridge_overlay([400,9858,0], 2, 7), Some("food_01_54"));
/// assert_eq!(fridge_overlay([400,9858,0], 1, 0), None);
/// ```
pub fn fridge_overlay(square: [i32; 3], object: i16, count: usize) -> Option<&'static str> {
    let [x, y, 0] = square else { return None };
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let key = [a, b, c, d, u8::try_from(object).ok()?];
    let row = VISUALS
        .binary_search_by_key(&key, |&[a, b, c, d, i, _]| [a, b, c, d, i])
        .ok()?;
    let [_, _, _, _, _, kind] = *VISUALS.get(row)?;
    match (kind, count) {
        (2 | 3, 0) => Some(""),
        (2, 1..=6) => Some("food_01_62"),
        (3, 1..=6) => Some("food_01_63"),
        (2, _) => Some("food_01_54"),
        (3, _) => Some("food_01_55"),
        _ => None,
    }
}

/// Checks a known ordinary door at the exact ground-floor `square` and object `index`.
///
/// The immutable address establishes no mutable lock, opening or collision state.
/// Returns false for unsupported stacks, including garage sections and double doors.
///
/// # Examples
///
/// ```
/// use world::geometry::ordinary_door;
/// assert!(ordinary_door([10768, 10267, 0], 3));
/// assert!(!ordinary_door([10768, 10267, 0], 2));
/// ```
pub fn ordinary_door(square: [i32; 3], index: i16) -> bool {
    door_slot(square, index).is_some()
}

/// Resolves the other side of a statically unobstructed door at `square` and `index`.
///
/// Returns the neighboring tile in XYZ coordinates. Unsupported or special
/// doors have no result. Callers must check mutable obstructions separately.
///
/// # Examples
///
/// ```
/// use world::geometry::door_neighbor;
/// assert_eq!(door_neighbor([10768, 10267, 0], 3), Some([10768, 10266, 0]));
/// assert_eq!(door_neighbor([10768, 10267, 0], 2), None);
/// ```
pub fn door_neighbor(square: [i32; 3], index: i16) -> Option<[i32; 3]> {
    let slot = door_slot(square, index)?;
    let [x, y, z] = square;
    match (DOOR_CONTROLS.get(slot / 4)? >> (2 * (slot % 4))) & 3 {
        1 if x > 0 => Some([x - 1, y, z]),
        2 if y > 0 => Some([x, y - 1, z]),
        _ => None,
    }
}

/// Returns the slot for the exact ground-level tile and object `index`, if indexed.
fn door_slot([x, y, z]: [i32; 3], index: i16) -> Option<usize> {
    let (x, y) = (u16::try_from(x).ok()?, u16::try_from(y).ok()?);
    if z != 0 || !matches!(index, 2 | 3) || x >= 0x8000 {
        return None;
    }
    let [a, b] = x.to_be_bytes();
    let [c, d] = y.to_be_bytes();
    DOORS
        .binary_search(&[a | (u8::from(index == 3) << 7), b, c, d])
        .ok()
}

/// Two verified glass landing surfaces for a single base-map window. See [`pane`].
///
/// The actor's tile determines which side can receive glass. These flags
/// describe static objects only. They do not authorize a strike or movement.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pane {
    /// Adjacent square west or north of the host, in tile coordinates.
    pub opposite: [i32; 3],
    /// The host permits the use selected by the caller, standing or glass.
    pub host_clear: bool,
    /// The other side permits that same use.
    pub opposite_clear: bool,
}

/// Resolves an exact window `index` on host `square` for a strike from either side.
///
/// Returns nothing on an unknown square, an unsupported floor or a wrong
/// object index. The owner checks the live pane, player and changed floor
/// contents before applying the corresponding glass placement.
///
/// # Examples
///
/// ```
/// use world::geometry::{pane, Pane};
/// let host = [10766, 10273, 0];
/// assert_eq!(pane(host, 3), Some(Pane {
///     opposite: [10765, 10273, 0],
///     host_clear: false,
///     opposite_clear: true,
/// }));
/// assert!(pane(host, 4).is_none());
/// ```
pub fn pane(square @ [x, y, z]: [i32; 3], index: i16) -> Option<Pane> {
    if z != 0 || !matches!(index, 1..=3) {
        return None;
    }
    if let Some(landing) = window_landing(square, index) {
        let opposite = match landing {
            Landing::Clear(tile) | Landing::Bed(tile) => tile,
        };
        return Some(Pane {
            opposite,
            host_clear: true,
            opposite_clear: matches!(landing, Landing::Clear(_)),
        });
    }
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let key = [a, b, c, d];
    let flags = if let Ok(i) = SIDES.binary_search_by(|row| row[..4].cmp(&key)) {
        let [.., flags] = *SIDES.get(i)?;
        if flags >= 32 || index != 2 + i16::from(flags >> 4) {
            return None;
        }
        flags
    } else {
        // All supplemental endpoints are clear. Keep their unrelated
        // room and object bits out of the obstruction test below.
        facade_flags(square, index)? & 3
    };
    let opposite = match flags & 3 {
        1 if x > 0 => [x - 1, y, z],
        2 if y > 0 => [x, y - 1, z],
        _ => return None,
    };
    Some(Pane {
        opposite,
        host_clear: flags & 4 == 0,
        opposite_clear: flags & 8 == 0,
    })
}

/// Resolves an exact facade object at `square` and `index`, if registered.
fn facade_flags([x, y, z]: [i32; 3], index: i16) -> Option<u8> {
    if z != 0 || !matches!(index, 1 | 3) {
        return None;
    }
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let i = FACADES
        .binary_search_by(|row| row[..4].cmp(&[a, b, c, d]))
        .ok()?;
    let [.., flags] = *FACADES.get(i)?;
    match (flags & 4, index) {
        (0, 1) if flags <= 2 => Some(flags),
        (4, 3) if flags < 64 => Some(flags),
        _ => None,
    }
}

/// Checks whether a pane at `square` and `index` has a verified opening sprite.
///
/// Returns both sides and the optional index of a directly attached
/// curtain. Unknown addresses, permanently locked definitions and
/// ambiguous objects have no result. Mutable locks are checked separately.
///
/// # Examples
///
/// ```
/// use world::geometry::opening;
/// let (_, curtain) = opening([10720,10630,0],3).ok_or("missing pane")?;
/// assert_eq!(curtain,Some(4));
/// # Ok::<(), &'static str>(())
/// ```
pub fn opening(square: [i32; 3], index: i16) -> Option<(Pane, Option<i16>)> {
    let sides = pane(square, index)?;
    if let Some(flags) = facade_flags(square, index) {
        return (flags & 4 != 0).then_some((sides, (flags & 8 != 0).then_some(index + 1)));
    }
    match pane_bits(square, WINDOW_CONTROLS)? {
        1 => Some((sides, None)),
        2 => Some((sides, Some(index + 1))),
        _ => None,
    }
}

/// Limits the first opening of a pane at `square` and `index` to verified room sides.
///
/// The returned [`Pane`] marks only unobstructed indoor sides as clear.
/// Returns nothing for an unknown or permanently locked sprite, a mismatched
/// address, or a pane without a clear room side. Unlike [`opening`], this
/// does not identify any object after the window, including a curtain.
///
/// # Examples
///
/// ```
/// let pane = world::geometry::indoor_opening([10774, 10270, 0], 2).ok_or("missing pane")?;
/// assert!(pane.opposite_clear && !pane.host_clear);
/// # Ok::<(), &'static str>(())
/// ```
pub fn indoor_opening(square: [i32; 3], index: i16) -> Option<Pane> {
    let mut sides = pane(square, index)?;
    let rooms = match facade_flags(square, index) {
        Some(flags) => flags >> 4,
        None => pane_bits(square, WINDOW_INTERIORS)?,
    };
    sides.host_clear &= rooms & 1 != 0;
    sides.opposite_clear &= rooms & 2 != 0;
    (sides.host_clear || sides.opposite_clear).then_some(sides)
}

/// Finds the pair of bits in `mask` for a verified pane at `square`, if present.
fn pane_bits([x, y, _]: [i32; 3], mask: &[u8]) -> Option<u8> {
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let find = |rows: &[[u8; 5]]| {
        rows.binary_search_by(|row| row[..4].cmp(&[a, b, c, d]))
            .ok()
    };
    let slot = find(WINDOWS).or_else(|| find(SIDES).map(|i| WINDOWS.len() + i))?;
    Some((mask.get(slot / 4)? >> (2 * (slot % 4))) & 3)
}

/// Resolves the glass landing for an intact pane approached from its own tile.
///
/// The object at `index` on `square` must be a supported ground-level pane
/// with a known clear opposite tile. Returns that tile in world coordinates
/// or `None` on another floor, frame, unsupported object or ambiguous landing.
/// The owner separately checks actor position and committed changes.
///
/// # Examples
///
/// ```
/// use world::geometry::window_glass;
/// assert_eq!(window_glass([10767, 10277, 0], 2), Some([10767, 10276, 0]));
/// assert_eq!(window_glass([10767, 10277, 0], 1), None);
/// ```
pub fn window_glass(square: [i32; 3], index: i16) -> Option<[i32; 3]> {
    match window_landing(square, index)? {
        Landing::Clear(tile) => Some(tile),
        Landing::Bed(_) => None,
    }
}

/// Opposite square for an indexed ground-level pane. See [`window_landing`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Landing {
    /// Loose glass can appear here.
    Clear(
        /// Ground-level X, Y and Z in tiles.
        [i32; 3],
    ),
    /// A solid bed prevents placement of any loose glass.
    Bed(
        /// Bed tile X, Y and Z. The actor must stay on the pane side.
        [i32; 3],
    ),
}

/// Resolves the opposite square for a timed impact on `square` at object `index`.
///
/// The actor must be on the host square. Returns nothing for an unknown
/// pane, unsupported floor or wrong object. [`window_glass`] excludes beds.
///
/// # Examples
///
/// ```
/// use world::geometry::{window_landing, Landing};
/// assert_eq!(window_landing([10758, 10267, 0], 2), Some(Landing::Bed([10757, 10267, 0])));
/// ```
pub fn window_landing([x, y, z]: [i32; 3], index: i16) -> Option<Landing> {
    if z != 0 || index != 2 {
        return None;
    }
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let key = [a, b, c, d];
    let i = WINDOWS.binary_search_by(|row| row[..4].cmp(&key)).ok()?;
    match WINDOWS.get(i)? {
        [_, _, _, _, 1] if x > 0 => Some(Landing::Clear([x - 1, y, z])),
        [_, _, _, _, 2] if y > 0 => Some(Landing::Clear([x, y - 1, z])),
        [_, _, _, _, 5] if x > 0 => Some(Landing::Bed([x - 1, y, z])),
        [_, _, _, _, 6] if y > 0 => Some(Landing::Bed([x, y - 1, z])),
        _ => None,
    }
}

/// Finds all blocked directions at `x`, `y`, `z`, or no mask outside `map`.
fn mask(map: &Index, x: u16, y: u16, z: i8) -> Option<u8> {
    let [a, b] = x.to_be_bytes();
    let [c, d] = y.to_be_bytes();
    let key = [a, b, c, d, z.to_be_bytes()[0]];
    let i = match map.rows.binary_search_by(|row| row[..5].cmp(&key)) {
        Ok(i) => i,
        Err(_) => map.rows.len() + map.sites.binary_search_by(|row| row[..5].cmp(&key)).ok()?,
    };
    MASKS.get(i).copied()
}

/// Converts a fractional `axis` to an adjacent tile offset relative to `target`.
///
/// Rejects nonfinite, distant or out-of-world coordinates before narrowing.
fn offset(axis: f32, target: u16) -> Option<i16> {
    match axis.floor() - f32::from(target) {
        -1.0 if target > 0 => Some(-1),
        0.0 => Some(0),
        1.0 if target < u16::MAX => Some(1),
        _ => None,
    }
}

/// Tests whether `position` is within static interaction range of `square` in tiles.
///
/// The actor must occupy the same floor and be within one tile per axis.
/// A known wall at either end of a diagonal blocks the interaction. The
/// target object's own solidity never prevents interaction on its square.
/// If neither endpoint is indexed, only distance and floor are checked.
/// The caller still checks ownership, live occupancy and reservations.
/// See the [module example](crate::geometry).
pub fn reachable(position: [f32; 3], square: [i32; 3]) -> bool {
    let [x, y, z] = square;
    let (Ok(x), Ok(y), Ok(z)) = (u16::try_from(x), u16::try_from(y), i8::try_from(z)) else {
        return false;
    };
    if !(-32..=31).contains(&z) || position[2].floor() != f32::from(z) {
        return false;
    }
    let (Some(dx), Some(dy)) = (offset(position[0], x), offset(position[1], y)) else {
        return false;
    };
    // Bits ascend in row order from northwest to southeast, omitting center.
    let bit = match (dx, dy) {
        (0, 0) => return true,
        (-1, -1) => 0,
        (0, -1) => 1,
        (1, -1) => 2,
        (-1, 0) => 3,
        (1, 0) => 4,
        (-1, 1) => 5,
        (0, 1) => 6,
        (1, 1) => 7,
        _ => return false,
    };
    let Some(map) = storage::catalog() else {
        return false;
    };
    if let Some(blocked) = mask(map, x, y, z) {
        return blocked & (1 << bit) == 0;
    }
    // A loose item can be outside the catalogs even when the actor is
    // standing on an indexed tile. Reversing the direction reverses the bits.
    let (Some(ax), Some(ay)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
        return false;
    };
    mask(map, ax, ay, z).is_none_or(|blocked| blocked & (1 << (7 - bit)) == 0)
}

mod floor_windows;
/// Supplemental signed-floor panes. See [floor_window].
pub use floor_windows::{
    FloorWindow, WindowCondition, WindowPlacement, closed_windows, floor_window, window_placement,
};

#[cfg(test)]
#[path = "../tests/unit/geometry.rs"]
mod tests;
