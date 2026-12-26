//! Exact building-door addresses and independently verified indoor sides.

/// One verified ordinary door with reachability from the two adjacent squares.
///
/// The host and the opposite tile always have the same floor.
/// See [map_door] for the address lookup.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MapDoor {
    /// Adjacent square across the door's west or north edge.
    pub opposite: [i32; 3],
    /// The host side is part of an indoor room.
    pub host_room: bool,
    /// The other side is part of an indoor room.
    pub opposite_room: bool,
    /// The map explicitly places the open variant before any saved changes.
    pub initially_open: bool,
}

/// Finds an operable ordinary door at the exact `square` and object `index`.
///
/// Absence includes unresolved geometry and closed doors without a verified indoor side.
/// The placed sprite determines the initial opening. Locks, keys and occupancy
/// require separate state.
///
/// # Examples
///
/// ```
/// use world::geometry::map_door;
/// assert!(map_door([0,0,0], -1).is_none());
/// ```
pub fn map_door([x, y, z]: [i32; 3], index: i16) -> Option<MapDoor> {
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let floor = i8::try_from(z).ok()?;
    if !(-32..=31).contains(&floor) || !(1..=127).contains(&index) {
        return None;
    }
    let key = [
        a,
        b,
        c,
        d,
        floor.to_be_bytes()[0],
        u8::try_from(index).ok()?,
    ];
    let records = &crate::storage::catalog()?.doors;
    let slot = records.binary_search_by(|row| row[..6].cmp(&key)).ok()?;
    let flags = *records.get(slot)?.last()?;
    let host_room = flags & 4 != 0;
    let opposite_room = flags & 8 != 0;
    let eligible = flags & 16 != 0;
    let initially_open = flags & 32 != 0;
    if !eligible || !(host_room || opposite_room || initially_open) {
        return None;
    }
    let opposite = match flags & 3 {
        1 if x > 0 => [x - 1, y, z],
        2 if y > 0 => [x, y - 1, z],
        _ => return None,
    };
    Some(MapDoor {
        opposite,
        host_room,
        opposite_room,
        initially_open,
    })
}
