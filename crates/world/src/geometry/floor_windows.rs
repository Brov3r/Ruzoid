//! Additional windows on any signed floor, disjoint from the original ground lists.

use super::Pane;

/// Verified sides and controls for a supplemental [floor_window].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FloorWindow {
    /// Full surface pair. An absent floor does not receive glass.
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
pub fn floor_window([x, y, z]: [i32; 3], index: i16) -> Option<FloorWindow> {
    if !(-32..=31).contains(&z) || !(0..=126).contains(&index) {
        return None;
    }
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let [floor] = i8::try_from(z).ok()?.to_be_bytes();
    let key = [a, b, c, d, floor];
    let rows = &crate::storage::catalog()?.windows;
    let i = rows.binary_search_by(|row| row[..5].cmp(&key)).ok()?;
    let [.., ordinal, flags] = *rows.get(i)?;
    if i16::from(ordinal) != index || flags & 12 == 0 {
        return None;
    }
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
    Some(FloorWindow {
        sides,
        operable,
        indoor: (operable && (indoor.host_clear || indoor.opposite_clear)).then_some(indoor),
        curtain: (operable && flags & 128 != 0).then_some(index + 1),
    })
}
