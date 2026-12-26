//! Read-only base terrain for signed levels of the Build 42.23.0 map.
//!
//! Lookups access only embedded bytes. Doors, windows, moving furniture,
//! vehicles and later edits must be checked against the live world.
//! See [tile] for examples.

mod codec;

/// Shared bounded subset reader for the static structure index.
pub(super) use codec::{contains, subset_size};

/// One step in a three-square staircase. See [tile].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Stairs {
    /// True for stairs rising northward, false for stairs rising westward.
    pub north: bool,
    /// Bottom 0, middle 1 or top 2, all on the same signed map level.
    pub step: u8,
}

/// Static collision and support on one square. See [tile].
///
/// The default value represents a known empty square. East and south
/// barriers are stored on the respective neighbors.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Tile {
    /// The surviving objects support a floor, including a stair step.
    pub floor: bool,
    /// An immovable solid blocks ordinary entry.
    pub solid: bool,
    /// A transparent solid remains after checking floors over water.
    pub solid_trans: bool,
    /// Exposed water with no usable floor above it.
    pub water: bool,
    /// A tree survives placement, independently of solidity.
    pub tree: bool,
    /// A fixed collider closes the west edge.
    pub west: bool,
    /// A fixed collider closes the north edge.
    pub north: bool,
    /// A southeast corner post is present.
    pub southeast: bool,
    /// A placed door leaf occupies the west axis before any changes.
    pub door_west: bool,
    /// A placed door leaf occupies the north axis before any changes.
    pub door_north: bool,
    /// A west-facing window frame or pane occupies this edge.
    pub window_west: bool,
    /// A north-facing window frame or pane occupies this edge.
    pub window_north: bool,
    /// A climbable obstacle crosses the west edge.
    pub hoppable_west: bool,
    /// A climbable obstacle crosses the north edge.
    pub hoppable_north: bool,
    /// A mutable furniture origin or landing requires an occupancy lookup.
    pub movable: bool,
    /// The room qualifies for the client's garage storage adjustment.
    pub vehicle_garage: bool,
    /// A fixed west cut participates in the reach check, excluding the moving leaf.
    pub cut_west: bool,
    /// A fixed north cut participates in the reach check, excluding the moving leaf.
    pub cut_north: bool,
    /// Staircase direction and height, or no stair object on this floor.
    pub stairs: Option<Stairs>,
}

/// The verified Build 42.23.0 directory and chunk payloads in RZT2 format.
static TERRAIN: &[u8; 21_337_031] = include_bytes!("../../data/terrain.bin");

/// Returns static terrain for the integer world coordinates `square`.
///
/// Returns nothing for unavailable levels, missing cells and unresolved
/// geometry. A known hole inside a declared level has no floor. The
/// lookup performs no allocation, locking, I/O or lazy initialization.
///
/// # Examples
///
/// ```
/// use world::geometry::terrain::tile;
/// assert!(tile([-1, 0, 0]).is_none());
/// assert!(tile([10770, 10270, 0]).is_some_and(|t| t.floor));
/// ```
pub fn tile(square: [i32; 3]) -> Option<Tile> {
    let mask = codec::lookup(TERRAIN, square)?;
    let stairs = match mask >> codec::STAIRS {
        0 => None,
        n @ 1..=6 => Some(Stairs {
            north: n & 1 != 0,
            step: u8::try_from((n - 1) / 2).ok()?,
        }),
        _ => return None,
    };
    Some(Tile {
        floor: mask & codec::FLOOR != 0,
        solid: mask & codec::SOLID != 0,
        solid_trans: mask & codec::SOLID_TRANS != 0,
        water: mask & codec::WATER != 0,
        tree: mask & codec::TREE != 0,
        west: mask & codec::WEST != 0,
        north: mask & codec::NORTH != 0,
        southeast: mask & codec::SOUTHEAST != 0,
        door_west: mask & codec::DOOR_WEST != 0,
        door_north: mask & codec::DOOR_NORTH != 0,
        window_west: mask & codec::WINDOW_WEST != 0,
        window_north: mask & codec::WINDOW_NORTH != 0,
        hoppable_west: mask & codec::HOPPABLE_WEST != 0,
        hoppable_north: mask & codec::HOPPABLE_NORTH != 0,
        movable: mask & codec::MOVABLE != 0,
        vehicle_garage: mask & codec::VEHICLE_GARAGE != 0,
        cut_west: mask & codec::CUT_WEST != 0,
        cut_north: mask & codec::CUT_NORTH != 0,
        stairs,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/geometry/terrain.rs"]
mod tests;
