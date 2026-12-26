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
pub fn map_door(square: [i32; 3], index: i16) -> Option<MapDoor> {
    let site = single_door(square, index)?;
    site.legacy.then_some(site.edge)
}

/// Initial geometry and control policy of one [single_door].
///
/// The placement exists even when its initial lock or obstruction cannot
/// be resolved. Only a verified control has a full-health value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SingleDoor {
    /// Original direction, room membership and initial position.
    pub edge: MapDoor,
    /// Full hit points for eligible ordinary leaves and gates.
    pub health: Option<i32>,
    /// A climbable gate clears both lock flags when operated.
    pub climbable: bool,
    /// The original verified ordinary-door subset used by [map_door].
    legacy: bool,
}

/// Returns the static single leaf at `square` and `index`, including locked doors.
///
/// Returns nothing for an absent object, unsupported address or multipart panel.
/// Check [SingleDoor::health] and the actor's current side before activation.
///
/// # Examples
///
/// ```
/// use world::geometry::single_door;
/// assert!(single_door([0, 0, 0], -1).is_none());
/// ```
pub fn single_door([x, y, z]: [i32; 3], index: i16) -> Option<SingleDoor> {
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
    let legacy = eligible && (host_room || opposite_room || initially_open);
    let health = match flags >> 6 {
        0 => legacy.then_some(500),
        1 => Some(500),
        _ => Some(100),
    };
    let opposite = match flags & 3 {
        1 if x > 0 => [x - 1, y, z],
        2 if y > 0 => [x, y - 1, z],
        _ => return None,
    };
    Some(SingleDoor {
        edge: MapDoor {
            opposite,
            host_room,
            opposite_room,
            initially_open,
        },
        legacy,
        climbable: flags >> 6 == 3,
        health,
    })
}

/// Static crossing direction and durable owner of one physical doorway.
///
/// See [door_obstacle] for the allocation-free lookup by host square.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DoorObstacle {
    /// Host of the saved leaf or the canonical end of a shared door.
    pub owner: [i32; 3],
    /// Object ordinal on the owner's tile, including zero on some panels.
    pub index: i16,
    /// The tested tile owns a north edge when true and a west edge otherwise.
    pub north: bool,
    /// Opening supplied by the initial sprite, before durable overrides.
    pub initially_open: bool,
}

/// Finds the door governing an ordinary crossing at `square`.
///
/// The indexed map has one door at most per tile. The result includes
/// locked leaves and partial groups, without granting control over them.
/// No result means an unknown tile, an unsupported floor or no placed door.
///
/// # Examples
///
/// ```
/// let door = world::geometry::door_obstacle([729, 12145, 0]).ok_or("missing door")?;
/// assert_eq!(door.owner, [729, 12145, 0]);
/// assert!(!door.initially_open);
/// # Ok::<(), &'static str>(())
/// ```
pub fn door_obstacle(square @ [x, y, z]: [i32; 3]) -> Option<DoorObstacle> {
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let key = [a, b, c, d, i8::try_from(z).ok()?.to_be_bytes()[0]];
    let rows = &crate::storage::catalog()?.doors;
    if let Ok(i) = rows.binary_search_by(|row| row[..5].cmp(&key)) {
        let &[.., index, flags] = rows.get(i)?;
        return Some(DoorObstacle {
            owner: square,
            index: i16::from(index),
            north: flags & 2 != 0,
            initially_open: flags & 32 != 0,
        });
    }
    let panel = panel_at(square)?;
    let owner = panel.owner().unwrap_or(panel);
    Some(DoorObstacle {
        owner: owner.square,
        index: owner.index,
        north: panel.north(),
        initially_open: panel.initially_open,
    })
}

/// One placed member of a double door or garage.
///
/// See [door_panel] for the original static square, [garage_group] and
/// [double_group] for validated assemblies, and [double_control] for
/// exact addresses after a supported pivot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DoorPanel {
    /// Host coordinates in whole tiles and signed floor.
    pub square: [i32; 3],
    /// Zero-based ordinal at the indicated position.
    pub index: i16,
    /// Tile across the original north or west edge, on the same floor.
    pub opposite: [i32; 3],
    /// The host belongs to an interior room.
    pub host_room: bool,
    /// The opposite tile belongs to an interior room.
    pub opposite_room: bool,
    /// The map explicitly placed the open sprite.
    pub initially_open: bool,
    /// The garage's interior-side marker selects the host when true.
    pub interior_side: bool,
    /// One-based leaf role. Garage middle sections all have role two.
    pub member: u8,
    /// True for a rolling garage, false for a double door.
    pub garage: bool,
}

/// Resolves the uniquely indexed panel at `square`, including ordinal zero.
///
/// No result means an absent or invalid static placement.
fn panel_at(square @ [x, y, z]: [i32; 3]) -> Option<DoorPanel> {
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let key = [a, b, c, d, i8::try_from(z).ok()?.to_be_bytes()[0]];
    let rows = &crate::storage::catalog()?.panels;
    let n = rows.binary_search_by(|row| row[..5].cmp(&key)).ok()?;
    let &[.., index, flags] = rows.get(n)?;
    let opposite = if flags & 1 == 0 {
        [x - 1, y, z]
    } else {
        [x, y - 1, z]
    };
    let role = flags >> 4;
    let (garage, initially_open, member) = match role {
        1..=4 => (false, false, role),
        5..=8 => (false, true, role - 4),
        9..=11 => (true, false, role - 8),
        12..=14 => (true, true, role - 11),
        _ => return None,
    };
    Some(DoorPanel {
        square,
        index: i16::from(index),
        opposite,
        host_room: flags & 4 != 0,
        opposite_room: flags & 8 != 0,
        initially_open,
        interior_side: flags & 2 != 0,
        member,
        garage,
    })
}

/// Finds a multipart door member at exact `square` and object `index`.
///
/// Returns nothing for an ordinary door, a different object or missing
/// coordinates. A single record does not establish a complete assembly.
///
/// # Examples
///
/// ```
/// use world::geometry::door_panel;
/// assert!(door_panel([0, 0, 0], -1).is_none());
/// ```
pub fn door_panel(square: [i32; 3], index: i16) -> Option<DoorPanel> {
    panel_at(square).filter(|p| p.index == index)
}

/// Geometry shared by the two multipart door families.
impl DoorPanel {
    /// Traces a saved state to the first panel without allocating a group.
    ///
    /// Only complete assemblies can have a saved override. A missing or
    /// inconsistent predecessor leaves the original placement in force.
    fn owner(self) -> Option<Self> {
        if self.member == 1 {
            return Some(self);
        }
        if !self.garage {
            let (along, inward) = footprint(self.member, self.initially_open)?;
            let root = panel_at(self.offset(-along, -inward))?;
            return (self.agrees(root) && root.member == 1).then_some(root);
        }
        // Even the longest garage has at most five predecessors.
        let mut current = self;
        for _ in 0..5 {
            current = panel_at(current.offset(-1, 0))?;
            if !self.agrees(current) || current.member == 3 {
                return None;
            }
            if current.member == 1 {
                return Some(current);
            }
        }
        None
    }

    /// Returns true for an edge separating north and south tiles.
    fn north(self) -> bool {
        self.square[1] != self.opposite[1]
    }

    /// Returns a host displaced by `along` and `inward` whole tiles.
    ///
    /// The private receiver is guaranteed to originate from a u16 map
    /// position. All displacements stay within the local assembly.
    fn offset(self, along: i32, inward: i32) -> [i32; 3] {
        let [x, y, z] = self.square;
        if self.north() {
            [x + along, y + inward, z]
        } else {
            [x + inward, y - along, z]
        }
    }

    /// Checks the original family, opening, axis and side of `other`.
    fn agrees(self, other: Self) -> bool {
        self.garage == other.garage
            && self.initially_open == other.initially_open
            && self.north() == other.north()
            && self.interior_side == other.interior_side
    }
}

/// Finds a complete static garage through the member at `square` and `index`.
///
/// Returns the selected panel, predecessors nearest first, then successors
/// nearest first. Two to six adjacent sections were verified on this map.
/// A gap, inconsistent profile, missing end, repeated end or excessive span
/// returns nothing. This lookup grants no action or mutable lock state.
///
/// # Examples
///
/// ```
/// use world::geometry::garage_group;
/// assert!(garage_group([0, 0, 0], -1).is_none());
/// ```
pub fn garage_group(square: [i32; 3], index: i16) -> Option<Vec<DoorPanel>> {
    let selected = door_panel(square, index).filter(|p| p.garage)?;
    let mut group = Vec::with_capacity(4);
    group.push(selected);
    for (step, edge) in [(-1, 1), (1, 3)] {
        let mut current = selected;
        while current.member != edge {
            if group.len() >= 6 {
                return None;
            }
            current = panel_at(current.offset(step, 0))?;
            if !selected.agrees(current) || (current.member != edge && current.member != 2) {
                return None;
            }
            group.push(current);
        }
    }
    Some(group)
}

/// Projects a one-based `member` into local longitudinal and inward offsets.
///
/// When `open`, the inner members pivot out of the closed doorway.
fn footprint(member: u8, open: bool) -> Option<(i32, i32)> {
    match (member, open) {
        (1..=4, false) => Some((i32::from(member) - 1, 0)),
        (1..=2, true) => Some((0, i32::from(member) - 1)),
        (3..=4, true) => Some((3, 4 - i32::from(member))),
        _ => None,
    }
}

/// Finds the four original members of a double door at `square` and `index`.
///
/// Returns members one through four in the client's traversal order
/// only when each expected position has the matching role and profile.
/// Split pairs, incomplete assemblies and garage sections return nothing.
/// Ordinals after a later movement require separate mutable world data.
///
/// # Examples
///
/// ```
/// use world::geometry::double_group;
/// assert!(double_group([0, 0, 0], -1).is_none());
/// ```
pub fn double_group(square: [i32; 3], index: i16) -> Option<[DoorPanel; 4]> {
    let selected = door_panel(square, index).filter(|p| !p.garage)?;
    let (origin, depth) = footprint(selected.member, selected.initially_open)?;
    let mut group = [selected; 4];
    for (slot, member) in group.iter_mut().zip(1..=4) {
        let (along, inward) = footprint(member, selected.initially_open)?;
        let other = panel_at(selected.offset(along - origin, inward - depth))?;
        if !selected.agrees(other) || other.member != member {
            return None;
        }
        *slot = other;
    }
    Some(group)
}

/// Root coordinates and compact movement proofs ordered by packed address.
static SWEEPS: &[[u8; 6]] = {
    let data: &[u8; 336 * 6] = include_bytes!("../../data/double-controls.bin");
    data.as_chunks::<6>().0
};

/// Two verified configurations of an initially closed four-member gate.
///
/// Look up the group with [double_control]. This static result never
/// overrides saved state or dynamic obstructions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DoubleControl {
    /// Original locations in client member order, starting with the root.
    pub closed: [DoorPanel; 4],
    /// Locations and ordinals after opening, in the same member order.
    ///
    /// The two outer members remain fixed. The original north flag and
    /// [DoorPanel::initially_open] stay unchanged on each projected panel.
    pub opened: [DoorPanel; 4],
    /// Initial per-panel health in hit points, before mutable damage.
    pub health: i32,
}

/// Resolves a proof through a closed `host`, rejecting inconsistent profiles.
fn verified_sweep(host: [i32; 3]) -> Option<DoubleControl> {
    let closed = double_group(host, 1)?;
    let [first, _, _, last] = closed;
    if first.initially_open || closed.iter().any(|p| p.index != 1) {
        return None;
    }
    let [x, y, z] = first.square;
    let [a, b] = u16::try_from(x).ok()?.to_be_bytes();
    let [c, d] = u16::try_from(y).ok()?.to_be_bytes();
    let key = [a, b, c, d, i8::try_from(z).ok()?.to_be_bytes()[0]];
    let n = SWEEPS.binary_search_by(|row| row[..5].cmp(&key)).ok()?;
    let &[.., flags] = SWEEPS.get(n)?;
    if flags & !15 != 0 || first.north() != (flags & 1 != 0) {
        return None;
    }
    let mut opened = closed;
    for (slot, anchor, bit) in [(1, first, 4), (2, last, 8)] {
        let next = opened.get_mut(slot)?;
        next.square = anchor.offset(0, 1);
        next.opposite = anchor.square;
        next.host_room = flags & bit != 0;
        next.opposite_room = anchor.host_room;
    }
    Some(DoubleControl {
        closed,
        opened,
        health: if flags & 2 != 0 { 100 } else { 500 },
    })
}

/// Finds a reversible double-door assembly by `square` and object `index`.
///
/// Either configuration can identify a group. The caller must compare the
/// selected member against the current configuration and check all eight
/// squares for mutable obstacles. A partial assembly, uncertain movement
/// or unmatched ordinal has no result. Only the two middle panels move.
///
/// # Examples
///
/// ```
/// use world::geometry::double_control;
/// let door = double_control([729, 12145, 0], 1).unwrap();
/// assert_eq!(door.opened[1].square, [729, 12146, 0]);
/// assert_eq!(double_control([729, 12146, 0], 1), Some(door));
/// ```
pub fn double_control(square @ [x, y, z]: [i32; 3], index: i16) -> Option<DoubleControl> {
    if index != 1 || u16::try_from(x).is_err() || u16::try_from(y).is_err() {
        return None;
    }
    if let Some(panel) = panel_at(square) {
        return (!panel.garage && panel.index == index)
            .then(|| verified_sweep(square))
            .flatten();
    }
    // Both possible inward destinations neighbor a fixed outer post.
    for post in [[x - 1, y, z], [x, y - 1, z]] {
        if let Some(control) = verified_sweep(post)
            && control
                .opened
                .iter()
                .any(|p| p.square == square && p.index == index)
        {
            return Some(control);
        }
    }
    None
}

#[cfg(test)]
#[path = "../../tests/unit/geometry/building_doors.rs"]
mod tests;
