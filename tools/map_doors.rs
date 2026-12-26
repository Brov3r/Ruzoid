//! Single-leaf door identities and static control checks on every signed floor.

use super::{Cell, Tile, definitions, invalid, map_audit::origins, map_rooms::interiors, read};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{self, Result, Write},
    path::Path,
};

/// X and Y in big-endian bytes and one signed floor byte.
type Address = [u8; 5];
/// Location, zero-based object ordinal and side flags.
type Door = [u8; 7];

/// Binds the open variants of ordinary closed leaves in `tiles`.
///
/// Each variant keeps its own geometry but shares its original axis.
/// Neither half of a forced-lock or special pair grants ordinary controls.
///
/// # Errors
///
/// Rejects a missing, conflicting or ambiguous sprite pair.
fn pairs(tiles: &mut HashMap<String, Tile>) -> Result<()> {
    let mut bindings = Vec::new();
    for (name, tile) in tiles.iter() {
        if tile.door == 0 || tile.multipart || tile.leaf_open {
            continue;
        }
        let (sheet, ordinal) = name.rsplit_once('_').ok_or_else(invalid)?;
        let offset = ordinal
            .parse::<usize>()
            .map_err(|_| invalid())?
            .checked_add(2)
            .ok_or_else(invalid)?;
        let other = format!("{sheet}_{offset}");
        let open = tiles.get(&other).ok_or_else(invalid)?;
        if !matches!(tile.door, 1 | 2) || open.door != 0 || open.multipart {
            return Err(invalid());
        }
        bindings.push((
            name.clone(),
            other,
            tile.door,
            open.special_door || tile.special_door,
        ));
    }
    for (name, other, axis, special) in bindings {
        tiles.get_mut(&name).ok_or_else(invalid)?.special_door = special;
        let open = tiles.get_mut(&other).ok_or_else(invalid)?;
        open.door = axis;
        open.leaf_open = true;
        open.special_door = special;
    }
    Ok(())
}

/// Returns the adjacent square across `axis` from `host`, including cell seams.
fn opposite(host: Address, axis: u8) -> Option<Address> {
    let [a, x, b, y, z] = host;
    let (mut u, mut v) = (u16::from_be_bytes([a, x]), u16::from_be_bytes([b, y]));
    match axis {
        1 => u = u.checked_sub(1)?,
        2 => v = v.checked_sub(1)?,
        _ => return None,
    }
    let [a, x] = u.to_be_bytes();
    let [b, y] = v.to_be_bytes();
    Some([a, x, b, y, z])
}

/// Locates an unambiguous single leaf on a host stack.
///
/// `parts` contains every layer in placement order. Returns the object
/// ordinal and axis with static eligibility and initial-open bits, or
/// absence if a layer can change the object type or its position.
fn leaf(parts: &[Tile]) -> Option<(u8, u8)> {
    let mut result = None;
    let mut ordinal = 0u8;
    let mut floor = None;
    let mut attached_base = false;
    let mut walls = 0;
    let mut frame = 0;
    let mut wall_frame = false;
    let mut glass = 0;
    let mut pillar = false;
    let mut anchor = false;
    let mut clear = true;
    for part in parts {
        if part.multipart && (part.door != 0 || part.door_wall == 0) {
            return None;
        }
        clear &= !part.blocks_glass && !part.special_surface && !part.special_door;
        if part.door != 0 {
            if result.is_some()
                || !matches!(part.door, 1 | 2)
                || part.floor
                || part.decoration
                || part.overlay
            {
                return None;
            }
            result = Some((ordinal, part.door | (u8::from(part.leaf_open) << 5)));
        } else {
            if part.frame != 0 {
                if frame != 0
                    || !matches!(part.frame, 1 | 2)
                    || part.frame & walls != 0
                    || part.overlay
                    || part.decoration
                {
                    return None;
                }
                frame = part.frame;
                wall_frame = part.wall_type;
            }
            if part.pane != 0 {
                let fixed = frame == 0 && part.permanent && part.full_window && !part.opens;
                if glass != 0 || (part.pane != frame && !fixed) || part.decoration || part.overlay {
                    return None;
                }
                glass = part.pane;
            }
            let rug =
                part.custom_item && part.rug && part.movable && !part.overlay && !part.decoration;
            let trailing_box =
                result.is_some() && part.carton != 0 && part.solid_trans && part.box_capacity();
            if (part.skip
                && !part.southeast
                && !part.attached_se
                && !rug
                && part.frame == 0
                && part.pane == 0)
                || (part.upper != 0 && !trailing_box)
            {
                return None;
            }
            if part.floor && part.diamond && !part.transparent_floor && floor == Some(true) {
                if result.is_some() || (ordinal != 1 && !(attached_base && part.attached_floor)) {
                    return None;
                }
                // Changing the base before the leaf leaves just one floor object.
                continue;
            }
            if part.countertop && anchor {
                continue;
            }
            if !part.switch && !part.countertop {
                if part.overlay {
                    let attached = if part.attached_se {
                        pillar
                    } else if part.attachment == 0 {
                        walls != 0 || pillar
                    } else {
                        walls & part.attachment != 0
                    };
                    if attached {
                        continue;
                    }
                } else if part.decoration {
                    continue;
                }
            }
            if part.floor && floor.is_none() {
                floor = Some(part.diamond);
                attached_base = part.attached_floor;
            }
            let cut = part.walls | part.glass_wall | part.frame;
            if let Some((index, _)) = &mut result
                && (cut != 0 || part.door_frame != 0 || part.ordered_wall || part.southeast)
            {
                *index = index.checked_add(1)?;
            }
            walls |= cut;
            pillar |= part.southeast;
            anchor |= part.anchor;
        }
        ordinal = ordinal.checked_add(1)?;
    }
    let (index, flags) = result?;
    if frame != 0 && glass == 0 && !wall_frame {
        return None;
    }
    clear &= flags & (frame | glass) == 0;
    (index < 127).then_some((index, flags | (u8::from(clear && floor == Some(true)) << 4)))
}

/// Resolves all `layers` at local `position` in `cell`.
///
/// The caller reuses `scratch` only for stacks containing a door. The
/// `rooms` lookup uses global coordinates across source cell boundaries.
///
/// # Errors
///
/// Rejects malformed or out-of-range tile ordinals.
fn site(
    cell: &Cell,
    position: [u8; 3],
    layers: &[u8],
    rooms: &HashSet<Address>,
    scratch: &mut Vec<Tile>,
) -> Result<Option<Door>> {
    let (words, []) = layers.as_chunks::<4>() else {
        return Err(invalid());
    };
    let tile = |word: &[u8; 4]| {
        let n = usize::try_from(u32::from_le_bytes(*word)).map_err(|_| invalid())?;
        cell.tiles.get(n).ok_or_else(invalid)
    };
    let mut found = false;
    for word in words {
        found |= tile(word)?.door != 0;
    }
    if !found {
        return Ok(None);
    }
    scratch.clear();
    for word in words {
        scratch.push(*tile(word)?);
    }
    let Some((index, mut flags)) = leaf(scratch) else {
        return Ok(None);
    };
    let [a, b] = cell.origin;
    let [x, y, z] = position;
    let host = [a, x, b, y, z];
    let other = opposite(host, flags & 3).ok_or_else(invalid)?;
    flags |= u8::from(rooms.contains(&host)) << 2;
    flags |= u8::from(rooms.contains(&other)) << 3;
    Ok(Some([a, x, b, y, z, index, flags]))
}

/// Scans the verified `media` map and creates a sorted `output` once.
///
/// # Errors
///
/// Rejects malformed inputs, existing files, writes under the game
/// installation, duplicate locations, excessive results and I/O errors.
/// Discard partial files if the write fails.
pub(super) fn run(media: &Path, output: &Path) -> Result<()> {
    let media = media.canonicalize()?;
    let parent = output.parent().ok_or_else(invalid)?.canonicalize()?;
    if parent.starts_with(media.parent().ok_or_else(invalid)?) || output.try_exists()? {
        return Err(invalid());
    }
    let map = media.join("maps").join("Muldraugh, KY");
    let rooms = interiors(&map)?;
    let mut tiles = definitions(&media)?;
    pairs(&mut tiles)?;
    let mut doors = Vec::new();
    let mut parts = Vec::new();
    for origin @ [a, b] in origins(&map, None)? {
        let header = read(&map.join(format!("{a}_{b}.lotheader")))?;
        let cell = Cell::parse(&header, origin, &tiles)?;
        if !cell.tiles.iter().any(|t| t.door != 0) {
            continue;
        }
        let pack = read(&map.join(format!("world_{a}_{b}.lotpack")))?;
        cell.scan(&pack, |layers, position| {
            if let Some(door) = site(&cell, position, layers, &rooms, &mut parts)? {
                if doors.len() >= 500_000 {
                    return Err(invalid());
                }
                doors.push(door);
            }
            Ok(())
        })?;
    }
    doors.sort_unstable();
    if doors.is_empty()
        || doors
            .windows(2)
            .any(|w| matches!(w, [a,b] if a.get(..5) == b.get(..5)))
    {
        return Err(invalid());
    }
    File::create_new(output)?.write_all(doors.as_flattened())?;
    let mut out = io::stdout().lock();
    writeln!(out, "doors\t{}", doors.len())?;
    for (label, mask, value) in [
        ("open", 32, 32),
        ("ordinary", 16, 16),
        ("two_interiors", 28, 28),
        ("host_interior", 28, 20),
        ("opposite_interior", 28, 24),
    ] {
        let count = doors
            .iter()
            .filter(|[_, _, _, _, _, _, f]| *f & mask == value)
            .count();
        writeln!(out, "{label}\t{count}")?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/map_doors.rs"]
mod tests;
