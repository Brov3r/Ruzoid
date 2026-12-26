//! Additional windows on any signed floor, disjoint from the original ground lists.

use super::Pane;

/// Verified sides and controls for a supplemental [floor_window].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FloorWindow {
    /// Full set of allowed stances. See [WindowPlacement::landing] for glass.
    pub sides: Pane,
    /// Verified ordinary opening sprite without a permanent lock.
    pub operable: bool,
    /// Unobstructed room sides that may initialize an ordinary opening.
    pub indoor: Option<Pane>,
    /// Immediate host-side curtain on a matched operable pane, if verified.
    pub curtain: Option<i16>,
}

/// Resolves an additional pane at the exact signed-floor `square` and object `index`.
///
/// Returns nothing on a misplaced index, unknown surface or address from
/// the earlier [ground lists](super::pane). Only a clear side can be
/// used as the standing position. The caller checks dynamic obstructions.
///
/// # Examples
///
/// ```
/// let w = world::geometry::floor_window([427, 9795, 1], 2).ok_or("missing pane")?;
/// assert!(w.operable && w.sides.host_clear && !w.sides.opposite_clear);
/// # Ok::<(), &'static str>(())
/// ```
pub fn floor_window(square: [i32; 3], index: i16) -> Option<FloorWindow> {
    window_placement(square, index)?.active
}

/// Returns the west (1) and north (2) edges with at least one closed pane.
///
/// The caller checks whether each intact object ordinal on `square` is
/// `open_or_broken` in the current world. Static damage is resolved here.
/// Bare frames and absent tiles contribute zero. This mask concerns reach
/// through the glass. Ordinary walking is blocked even by a bare frame.
///
/// # Examples
///
/// ```
/// use world::geometry::closed_windows;
/// let corner = [96, 8948, 0];
/// assert_eq!(closed_windows(corner, |_| false), 3);
/// assert_eq!(closed_windows(corner, |index| index == 1), 2);
/// ```
pub fn closed_windows([x, y, z]: [i32; 3], mut open_or_broken: impl FnMut(i16) -> bool) -> u8 {
    let (Ok(x), Ok(y), Ok(z)) = (u16::try_from(x), u16::try_from(y), i8::try_from(z)) else {
        return 0;
    };
    let [a, b] = x.to_be_bytes();
    let [c, d] = y.to_be_bytes();
    let key = [a, b, c, d, z.to_be_bytes()[0]];
    let Some(catalog) = crate::storage::catalog() else {
        // A server validates the catalog at startup. Never advertise
        // clear glass to a direct caller if the catalog is unavailable.
        return 3;
    };
    let rows = &catalog.windows;
    let start = rows.partition_point(|row| row[..5] < key[..]);
    if rows.get(start).is_some_and(|row| row[..5] == key) {
        let mut blocked = 0;
        for &[.., index, flags, metadata] in rows.iter().skip(start).take_while(|r| r[..5] == key) {
            if !matches!(metadata >> 2, 1 | 2) && !open_or_broken(i16::from(index)) {
                blocked |= flags & 3;
            }
        }
        return blocked;
    }
    if z != 0 {
        return 0;
    }
    // The three disjoint ground indexes predate the signed-floor format.
    // Each has one pane per host, and no supplemental row at that host.
    let find = |rows: &[[u8; 5]]| {
        let slot = rows.binary_search_by(|row| row[..4].cmp(&key[..4])).ok()?;
        let &[.., flags] = rows.get(slot)?;
        Some(flags)
    };
    let pane = find(super::WINDOWS)
        .map(|flags| (2, flags))
        .or_else(|| find(super::SIDES).map(|flags| (2 + i16::from(flags >> 4), flags)))
        .or_else(|| find(super::FACADES).map(|flags| (1 + i16::from((flags & 4) >> 1), flags)));
    match pane {
        Some((index, flags)) if !open_or_broken(index) => flags & 3,
        _ => 0,
    }
}

/// Static state of a placed window before applying saved changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowCondition {
    /// Intact pane, possibly with no accessible standing surface.
    Intact,
    /// The map already contains this shattered pane.
    Shattered,
    /// The glass is already removed in the map.
    Removed,
    /// An invincible edge guards the window.
    Protected,
    /// No checked replacement model for an impact.
    UnknownModel,
    /// Furniture may change the opposite landing, independently of standing.
    Mutable,
    /// At least one surface has no trusted collision information.
    UnknownSurface,
}

/// Static placement at a specific object ordinal, including unreachable panes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowPlacement {
    /// Base state of the map-authored glass.
    pub condition: WindowCondition,
    /// Exact permitted stances and controls, absent without an authorized approach.
    pub active: Option<FloorWindow>,
    /// Static glass surfaces. A mutable opposite side needs a separate live check.
    pub landing: Pane,
    /// Another window with an earlier ordinal occupies the same square.
    pub secondary: bool,
}

/// Finds a supplemental placement at `square` and `index`, including pre-damaged glass.
///
/// Returns nothing on an unknown address, unsupported floor or invalid ordinal.
/// Only [WindowPlacement::active] can authorize changes. The owner must also
/// check the current state and the actor's position.
///
/// # Examples
///
/// ```
/// use world::geometry::{window_placement, WindowCondition};
/// let site = window_placement([406, 9649, 0], 1).ok_or("missing pane")?;
/// assert_eq!(site.condition, WindowCondition::Removed);
/// assert!(site.active.is_none());
/// # Ok::<(), &'static str>(())
/// ```
pub fn window_placement([x, y, z]: [i32; 3], index: i16) -> Option<WindowPlacement> {
    if !(-32..=31).contains(&z) || !(0..=126).contains(&index) {
        return None;
    }
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let [floor] = i8::try_from(z).ok()?.to_be_bytes();
    let key = [a, b, c, d, floor, u8::try_from(index).ok()?];
    let rows = &crate::storage::catalog()?.windows;
    let i = rows.binary_search_by(|row| row[..6].cmp(&key)).ok()?;
    let [.., flags, metadata] = *rows.get(i)?;
    let secondary = i
        .checked_sub(1)
        .and_then(|n| rows.get(n))
        .is_some_and(|row| row[..5] == key[..5]);
    let condition = match metadata >> 2 {
        0 => WindowCondition::Intact,
        1 => WindowCondition::Shattered,
        2 => WindowCondition::Removed,
        3 => WindowCondition::Protected,
        4 => WindowCondition::UnknownModel,
        5 => WindowCondition::Mutable,
        6 => WindowCondition::UnknownSurface,
        _ => return None,
    };
    let opposite = match flags & 3 {
        1 if x > 0 => [x - 1, y, z],
        2 if y > 0 => [x, y - 1, z],
        _ => return None,
    };
    let sides = Pane {
        opposite,
        host_clear: flags & 4 != 0,
        opposite_clear: flags & 8 != 0,
    };
    let operable = flags & 64 != 0;
    let indoor = Pane {
        opposite,
        host_clear: sides.host_clear && flags & 16 != 0,
        opposite_clear: sides.opposite_clear && flags & 32 != 0,
    };
    let active = (matches!(
        condition,
        WindowCondition::Intact | WindowCondition::Mutable
    ) && flags & 12 != 0)
        .then_some(FloorWindow {
            sides,
            operable,
            indoor: (operable && (indoor.host_clear || indoor.opposite_clear)).then_some(indoor),
            curtain: (operable && flags & 128 != 0).then_some(index + 1),
        });
    Some(WindowPlacement {
        condition,
        active,
        secondary,
        landing: Pane {
            opposite,
            host_clear: active.is_some() && sides.host_clear && metadata & 1 == 0,
            opposite_clear: active.is_some()
                && condition != WindowCondition::Mutable
                && sides.opposite_clear
                && metadata & 2 == 0,
        },
    })
}

#[cfg(test)]
#[path = "../../tests/unit/geometry/floor_windows.rs"]
mod tests;
