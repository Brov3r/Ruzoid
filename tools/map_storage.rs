//! Stationary compartments attached to independently ordered map objects.
//!
//! The established index supplies policy only. The shared object projection
//! must independently identify the parent of every retained compartment.

use super::{Cell, Record, Site, Tile, UNSTOCKED, invalid, map_order};
use std::collections::HashMap;
use std::io::{Error, ErrorKind, Result};

/// Upper bound shared with the original storage discovery pass.
const LIMIT: usize = 8_000_000;

/// Transient constructor flag distinguishing a fire object from ordinary shelving.
const FIRE: u8 = 0x40;

/// Transient physical rack marker independent of the effective room profile.
const RACK: u8 = 0x20;

/// Identifies a raw layer that contributed just one ordinary policy ordinal.
pub(super) fn prior(t: &Tile) -> bool {
    !t.skip
        && !t.floor
        && !t.overlay
        && !t.decoration
        && !t.switch
        && !t.countertop
        && !t.anchor
        && !t.freezer
        && !primary(t)
        && t.walls == 0
        && t.opaque == 0
        && !t.opening
}

/// Identifies a declared primary slot independently of its room's loot policy.
///
/// Crop markers and troughs are excluded by the property reader. A fireplace
/// has a dedicated constructor even when its sprite also has a wall overlay.
fn primary(tile: &Tile) -> bool {
    tile.profile != 0 || tile.unstocked || tile.storage_fire
}

/// Resolves each storage parent among the ordered `layers` of `cell` at `position`.
///
/// Appends exact compartment addresses to `out` without any item generation
/// and records passive declarations in `feeders`.
/// A custom item can add components to a parent without changing its ordinal.
/// Explicit entity scripts and unidentified object order grant no new slot.
///
/// # Errors
///
/// Rejects invalid framing, tile references and excessive output. Discard all
/// partial records if the scan fails.
pub(super) fn collect(
    cell: &Cell,
    layers: &[u8],
    [x, y, z]: [u8; 3],
    out: &mut Vec<Record>,
    feeders: &mut Vec<Feeder>,
) -> Result<()> {
    let (words, []) = layers.as_chunks::<4>() else {
        return Err(invalid());
    };
    if words.len() > 256 {
        return Err(invalid());
    }
    let tile = |word: &[u8; 4]| {
        let id = usize::try_from(u32::from_le_bytes(*word)).map_err(|_| invalid())?;
        cell.tiles.get(id).copied().ok_or_else(invalid)
    };
    // Avoid allocating an object list on empty ground or ordinary walls.
    let mut needed = false;
    for word in words {
        let part = tile(word)?;
        if primary(&part) || part.freezer || part.storage_trough.is_some() {
            needed = true;
            break;
        }
    }
    if !needed {
        return Ok(());
    }
    let parts = words.iter().map(tile).collect::<Result<Vec<_>>>()?;
    let Some(order) = map_order::resolve(&parts) else {
        return Ok(());
    };
    let [a, b] = cell.origin;
    for (layer, part) in parts.iter().enumerate() {
        if part.storage_restricted {
            continue;
        }
        let Some(object) = order.ordinal(layer) else {
            continue;
        };
        if let Some(owner) = part.storage_trough {
            if feeders.len() >= LIMIT {
                return Err(invalid());
            }
            feeders.push(([a, x, b, y, z, object], owner));
            continue;
        }
        let mut append = |index, profile, capacity: u8| -> Result<()> {
            if out.len() >= LIMIT {
                return Err(invalid());
            }
            let limit = if capacity == 0 { 16 } else { capacity.min(32) };
            out.push([a, x, b, y, z, object, index, UNSTOCKED | profile, limit]);
            Ok(())
        };
        let main = primary(part);
        if main {
            let kind = if part.storage_fire {
                FIRE | 6
            } else if part.profile == 5 {
                // Only clothingrack sets this raw profile. The historical
                // policy pass may assign 5 to other objects by room name.
                RACK | 6
            } else if part.profile == 10 {
                10
            } else {
                6
            };
            append(0, kind, part.capacity)?;
        }
        if part.freezer {
            append(u8::from(main), 10, part.cold_capacity)?;
        }
    }
    Ok(())
}

/// Preserves established policy in sorted `records` and adds projected `candidates`.
///
/// Storage next to a fixed door or pane has a separate parent. Movable
/// furniture `sites` still reserve an entire square because their contents
/// can move to another location. Both input arrays are in scanner format.
/// Returns sorted, zero-based 24-bit row numbers for physical clothing racks.
///
/// # Errors
///
/// Rejects duplicate projections, displaced addresses, capacity mismatches
/// and ambiguous furniture ownership before replacing the output.
pub(super) fn merge(
    records: &mut Vec<Record>,
    mut candidates: Vec<Record>,
    sites: &[Site],
) -> Result<Vec<[u8; 3]>> {
    candidates.sort_unstable();
    if candidates
        .windows(2)
        .any(|pair| matches!(pair, [a,b] if a.get(..7) == b.get(..7)))
    {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "duplicate storage projection",
        ));
    }
    let mut unresolved = 0usize;
    for previous in records.iter() {
        let [a, x, b, y, z, obj, index, _, limit] = *previous;
        let key = [a, x, b, y, z, obj, index];
        let Some(row) = candidates
            .binary_search_by(|row| row[..7].cmp(&key))
            .ok()
            .and_then(|i| candidates.get_mut(i))
        else {
            unresolved += 1;
            continue;
        };
        let [.., kind, capacity] = *row;
        // Old shelves could occupy the address of an independent fireplace
        // when its wall overlay was previously folded into the wall. Existing
        // saves retain their limits. Fresh slots use the real owner's limit.
        if kind & FIRE != 0 {
            continue;
        }
        if capacity != limit {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!("storage capacity conflict at {key:?}"),
            ));
        }
        *row = *previous;
        row[7] |= kind & RACK;
    }
    if unresolved != 0 {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!("unresolved established storage addresses: {unresolved}"),
        ));
    }
    candidates.retain(|row| {
        sites
            .binary_search_by(|site| site[..5].cmp(&row[..5]))
            .is_err()
            || records
                .binary_search_by(|old| old[..7].cmp(&row[..7]))
                .is_ok()
    });
    let mut racks = Vec::new();
    for (number, [_, _, _, _, _, _, _, kind, _]) in candidates.iter_mut().enumerate() {
        if *kind & RACK != 0 {
            let [0, a, b, c] = u32::try_from(number).map_err(|_| invalid())?.to_be_bytes() else {
                return Err(invalid());
            };
            racks.push([a, b, c]);
        }
        *kind &= !(FIRE | RACK);
    }
    *records = candidates;
    Ok(racks)
}

/// Passive declaration and the projected owner of its sprite grid.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    /// A declaration without the feeding trough class.
    Untyped,
    /// A typed owner or a member aimed at the final sprite of its grid.
    Typed {
        /// Scan-local identity shared by one sheet, group, name and facing.
        group: u32,
        /// Positive displacement to the owner, or zero for an owner.
        offset: [u8; 2],
    },
}

/// Minimal facts retained while reading one sprite, borrowing the TDEF input.
#[derive(Default)]
pub(super) struct Properties<'a> {
    /// True for explicit feeding trough objects.
    typed: bool,
    /// Whether this sprite participates in movable grid construction.
    movable: bool,
    /// Parent group from the current sprite sheet.
    group: &'a str,
    /// Object name within that group.
    name: &'a str,
    /// Direction of the grid.
    face: &'a str,
    /// Horizontal grid coordinates, absent on a standalone object.
    position: &'a str,
}

/// Reads only the properties needed to distinguish a grid from its rotations.
impl<'a> Properties<'a> {
    /// Records a single property with its original `key` and borrowed `value`.
    pub(super) fn observe(&mut self, key: &str, value: &'a str) {
        match key {
            "IsoType" => self.typed = value == "IsoFeedingTrough",
            "IsMoveAble" => self.movable = true,
            "GroupName" => self.group = value,
            "CustomName" => self.name = value,
            "Facing" => self.face = value,
            "SpriteGridPos" => self.position = value,
            _ => {}
        }
    }
}

/// One sheet's typed grid positions keyed by group, custom name and facing.
#[derive(Default)]
pub(super) struct Grids<'a> {
    /// Member indices and positions include pieces with no slot declaration.
    members: HashMap<[&'a str; 3], Vec<(usize, [u8; 2])>>,
}

/// Resolves each typed sprite grid before scanning the lot packs.
impl<'a> Grids<'a> {
    /// Records `p` for `index`, recognizing standalone declarations on `tile`.
    ///
    /// # Errors
    ///
    /// Rejects malformed or unsupported typed grid declarations.
    pub(super) fn insert(
        &mut self,
        p: Properties<'a>,
        index: usize,
        tile: &mut Tile,
    ) -> Result<()> {
        if !p.typed {
            return Ok(());
        }
        if matches!(p.position, "" | "None") {
            if tile.storage_trough.is_some() {
                tile.storage_trough = Some(Owner::Typed {
                    group: 0,
                    offset: [0; 2],
                });
            }
            return Ok(());
        }
        let key = [p.group, p.name, p.face];
        if !p.movable || key.iter().any(|name| name.is_empty()) {
            return Err(invalid());
        }
        let (x, y) = p.position.split_once(',').ok_or_else(invalid)?;
        let point = [
            x.parse::<u8>().map_err(|_| invalid())?,
            y.parse::<u8>().map_err(|_| invalid())?,
        ];
        if point.iter().any(|&v| v > 127) {
            return Err(invalid());
        }
        self.members.entry(key).or_default().push((index, point));
        Ok(())
    }

    /// Sets offsets on declared `tiles` of `sheet` using distinct `group` numbers.
    ///
    /// # Errors
    ///
    /// Rejects incomplete, repeated or missing definitions before map projection.
    pub(super) fn resolve(
        self,
        sheet: &str,
        group: &mut u32,
        tiles: &mut HashMap<String, Tile>,
    ) -> Result<()> {
        for mut grid in self.members.into_values() {
            *group = group.checked_add(1).ok_or_else(invalid)?;
            let right = grid.iter().map(|(_, p)| p[0]).max().ok_or_else(invalid)?;
            let bottom = grid.iter().map(|(_, p)| p[1]).max().ok_or_else(invalid)?;
            grid.sort_unstable_by_key(|(_, p)| *p);
            if grid.len() != (usize::from(right) + 1) * (usize::from(bottom) + 1)
                || grid
                    .windows(2)
                    .any(|w| matches!(w, [(_, a), (_, b)] if a == b))
            {
                return Err(invalid());
            }
            for (index, [x, y]) in grid {
                let tile = tiles
                    .get_mut(&format!("{sheet}_{index}"))
                    .ok_or_else(invalid)?;
                if tile.storage_trough.is_some() {
                    tile.storage_trough = Some(Owner::Typed {
                        group: *group,
                        offset: [right - x, bottom - y],
                    });
                }
            }
        }
        Ok(())
    }
}

/// An exact six-byte object address and its sheet-local ownership evidence.
pub(super) type Feeder = ([u8; 6], Owner);

/// Validates passive `feeders` against ordinary `records` and returns sorted links.
///
/// Valid links point at one same-grid owner, possibly in the next cell.
/// Two 254 bytes mean a declaration without the typed class. Two 255 bytes
/// mean a projected link has no unique matching owner on its target square.
///
/// # Errors
///
/// Rejects duplicate objects, active storage collisions and coordinate overflow.
pub(super) fn links(mut feeders: Vec<Feeder>, records: &[Record]) -> Result<Vec<[u8; 8]>> {
    feeders.sort_unstable_by_key(|f| f.0);
    let mut links = Vec::with_capacity(feeders.len());
    let mut previous = None;
    for &(key @ [a, x, b, y, z, object], owner) in &feeders {
        if previous == Some(key) || records.binary_search_by(|row| row[..6].cmp(&key)).is_ok() {
            return Err(invalid());
        }
        previous = Some(key);
        let [dx, dy] = match owner {
            Owner::Untyped => [254; 2],
            Owner::Typed { offset: [0, 0], .. } => [0; 2],
            Owner::Typed {
                group,
                offset: offset @ [dx, dy],
            } => {
                let advance = |bytes, delta| {
                    u16::from_be_bytes(bytes)
                        .checked_add(u16::from(delta))
                        .map(u16::to_be_bytes)
                        .ok_or_else(invalid)
                };
                let [c, u] = advance([a, x], dx)?;
                let [d, v] = advance([b, y], dy)?;
                let target = [c, u, d, v, z];
                let i = feeders.partition_point(|(row, _)| row[..5] < target[..]);
                let mut hits = feeders
                    .iter()
                    .skip(i)
                    .take_while(|(row, _)| row[..5] == target);
                if matches!(hits.next(), Some((_, Owner::Typed { group: g, offset: [0,0] })) if *g == group)
                    && hits.next().is_none()
                {
                    offset
                } else {
                    [255; 2]
                }
            }
        };
        links.push([a, x, b, y, z, object, dx, dy]);
    }
    Ok(links)
}

#[cfg(test)]
#[path = "tests/map_storage.rs"]
mod tests;
