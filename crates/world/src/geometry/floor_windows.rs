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
