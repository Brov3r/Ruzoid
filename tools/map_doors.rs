//! Single doors and multipart opening profiles on every signed floor.

use super::{
    Cell, Tile, definitions, invalid, map_audit::origins, map_order, map_rooms::interiors, read,
};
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

/// Checks the opened sprite corresponding to a particular closed double panel.
///
/// The first two northern panels swing west, the last two east. For a
/// western assembly the first two face south and the last two north.
fn paired_panel(name: &str, part: &Tile, tiles: &HashMap<String, Tile>) -> Option<bool> {
    let (shift, swing) = match (part.door, part.door_panel) {
        (2, 1) => (5, 0),
        (2, 2) => (3, 0),
        (2, 3 | 4) => (4, 1),
        (1, 1 | 2) => (4, 2),
        (1, 3) => (5, 0),
        (1, 4) => (3, 0),
        _ => return None,
    };
    let (sheet, id) = name.rsplit_once('_')?;
    let next = id.parse::<usize>().ok()?.checked_add(shift)?;
    let open = tiles.get(&format!("{sheet}_{next}"))?;
    Some(
        open.door == 3 - part.door
            && open.door_panel == part.door_panel + 4
            && open.leaf_open
            && !part.leaf_open
            && open.door_swing == swing
            && open.door_fence == part.door_fence
            && !open.door_forced
            && !part.door_forced
            && !open.blocks_glass
            && !open.special_surface,
    )
}

/// Binds the open variants of ordinary closed leaves in `tiles`.
///
/// Each variant keeps its own geometry but shares its original axis.
/// Neither half of a forced-lock or special pair grants ordinary controls.
///
/// # Errors
///
/// Rejects a missing, conflicting or ambiguous sprite pair.
pub(super) fn pairs(tiles: &mut HashMap<String, Tile>) -> Result<()> {
    let mut bindings = Vec::new();
    let mut movable = Vec::new();
    for (name, tile) in tiles.iter() {
        if (1..=4).contains(&tile.door_panel) && paired_panel(name, tile, tiles) == Some(true) {
            movable.push(name.clone());
        }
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
    for name in movable {
        tiles.get_mut(&name).ok_or_else(invalid)?.door_motion = true;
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
/// `parts` contains every layer in placement order. The shared resolver
/// supplies the ordinal. The local checks only restrict initial controls
/// and reject unverified surfaces, locks, frames or moving parts.
fn leaf(parts: &[Tile]) -> Option<(u8, u8)> {
    let order = map_order::resolve(parts)?;
    let mut result = None;
    let mut floor = None;
    let mut frame = 0;
    let mut wall_frame = false;
    let mut glass = 0;
    let mut clear = true;
    for (i, part) in parts.iter().enumerate() {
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
            result = Some((
                order.ordinal(i)?,
                part.door | (u8::from(part.leaf_open) << 5),
            ));
            continue;
        }
        if part.frame != 0 {
            if frame != 0
                || !matches!(part.frame, 1 | 2)
                || parts
                    .get(..i)?
                    .iter()
                    .any(|wall| (wall.walls | wall.glass_wall) & part.frame != 0)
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
        let rug = part.custom_item && part.rug && part.movable && !part.overlay && !part.decoration;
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
        if part.floor && !part.decoration && !part.overlay {
            if let Some((diamond, attached)) = floor {
                // A late second diamond base requires explicit attachments
                // when a wall has already been inserted.
                if diamond
                    && part.diamond
                    && !part.transparent_floor
                    && (result.is_some()
                        || (!(attached && part.attached_floor)
                            && parts.get(..i)?.iter().any(|p| p.walls != 0)))
                {
                    return None;
                }
            } else {
                floor = Some((part.diamond, part.attached_floor));
            }
        }
    }
    let (index, flags) = result?;
    if frame != 0 && glass == 0 && !wall_frame {
        return None;
    }
    clear &= flags & (frame | glass) == 0 && matches!(floor, Some((true, _)));
    (index < 127).then_some((index, flags | (u8::from(clear) << 4)))
}

/// Classifies additional single-leaf controls after the original `flags`.
///
/// Only the leaf's own material, lock and climbing properties affect its
/// activation. The host obstruction check uses surviving objects in `parts`.
fn supplemental(parts: &[Tile], flags: u8) -> u8 {
    let Some(door) = parts.iter().find(|t| t.door != 0) else {
        return 0;
    };
    if door.door_forced || (!door.door_hoppable && flags & 44 == 0) {
        return 0;
    }
    let Some(order) = map_order::resolve(parts) else {
        return 0;
    };
    if parts.iter().enumerate().any(|(i, part)| {
        (part.solid || part.solid_trans || part.order.tree) && order.ordinal(i).is_some()
    }) {
        return 0;
    }
    match (door.door_fence, door.door_hoppable) {
        (true, true) => 192,
        (true, false) => 128,
        (false, false) => 64,
        (false, true) => 0,
    }
}

/// Resolves a multipart leaf from its own declaration in `parts`.
///
/// Returns its square-local ordinal and the panel flag byte before
/// room membership is added, or absence on conflicting geometry.
fn panel(parts: &[Tile]) -> Option<(u8, u8)> {
    let mut leaves = parts.iter().enumerate().filter(|(_, part)| part.door != 0);
    let (layer, part) = leaves.next()?;
    if leaves.next().is_some()
        || !matches!(part.door, 1 | 2)
        || !(1..=14).contains(&part.door_panel)
        || (part.door_panel <= 8 && part.door_interior)
        || part.leaf_open != matches!(part.door_panel,5..=8 | 12..=14)
    {
        return None;
    }
    let index = map_order::resolve(parts)?.ordinal(layer)?;
    let flags = (part.door_panel << 4) | (u8::from(part.door_interior) << 1) | (part.door - 1);
    (index <= 127).then_some((index, flags))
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
    let multipart = scratch.iter().any(|t| t.door_panel != 0);
    let (index, mut flags) = if multipart {
        panel(scratch)
    } else {
        leaf(scratch)
    }
    .ok_or_else(invalid)?;
    let edge = if multipart {
        1 + (flags & 1)
    } else {
        flags & 3
    };
    let [a, b] = cell.origin;
    let [x, y, z] = position;
    let host = [a, x, b, y, z];
    let other = opposite(host, edge).ok_or_else(invalid)?;
    flags |= u8::from(rooms.contains(&host)) << 2;
    flags |= u8::from(rooms.contains(&other)) << 3;
    if !multipart && flags & 16 == 0 {
        flags |= supplemental(scratch, flags);
    }
    Ok(Some([a, x, b, y, z, index, flags]))
}

/// Returns the closed row and inward row swept around `root`.
///
/// The returned positions cross LOTP or chunk seams normally. Coordinates
/// outside unsigned map space have no valid footprint.
fn footprint([a, x, b, y, z]: Address, north: bool) -> Option<[Address; 8]> {
    let (u, v) = (u16::from_be_bytes([a, x]), u16::from_be_bytes([b, y]));
    let mut squares = [[0; 5]; 8];
    for (n, square) in (0u16..).zip(&mut squares) {
        let (along, depth) = (n % 4, n / 4);
        let (xx, yy) = if north {
            (u.checked_add(along)?, v.checked_add(depth)?)
        } else {
            (u.checked_add(depth)?, v.checked_sub(along)?)
        };
        let [a, x] = xx.to_be_bytes();
        let [b, y] = yy.to_be_bytes();
        *square = [a, x, b, y, z];
    }
    Some(squares)
}

/// Checks a complete host or landing stack for reversible append at index 1.
///
/// Returns whether the panel is a fence on a host, or false for bare ground.
/// A stack that can obstruct the two-by-two sweep has no result.
fn sweep_stack(parts: &[Tile], member: u8) -> Option<bool> {
    let order = map_order::resolve(parts)?;
    let mut floor = false;
    let mut fence = None;
    for (i, p) in parts.iter().enumerate() {
        if p.blocks_glass
            || p.special_surface
            || p.frame | p.glass_wall | p.door_frame | p.pane != 0
            || p.overlay
            || p.southeast
            || p.walls != p.door_wall
            || p.door_wall & !p.door != 0
        {
            return None;
        }
        match order.ordinal(i) {
            Some(0) if p.floor && p.diamond && !p.opening && p.door == 0 => floor = true,
            Some(1) if member != 0 && p.door_panel == member && p.door_motion => {
                fence = Some(p.door_fence);
            }
            None if (p.decoration || (p.floor && p.diamond)) && p.door == 0 && !p.opening => (),
            _ => return None,
        }
    }
    if !floor || fence.is_some() != (member != 0) {
        return None;
    }
    Some(fence.unwrap_or(false))
}

/// Revisits only complete double-door assemblies in `map`.
///
/// `tiles` provides verified sprite pairs. `panels` supplies the exact
/// closed ordinals and `rooms` provides membership of the two new hosts.
/// The sorted output stores one root and its control bits per safe sweep.
///
/// # Errors
///
/// Rejects malformed inputs, unresolved layer references and I/O errors.
fn controls(
    map: &Path,
    tiles: &HashMap<String, Tile>,
    panels: &[Door],
    rooms: &HashSet<Address>,
) -> Result<Vec<[u8; 6]>> {
    let mut groups = Vec::new();
    let mut shared = HashSet::new();
    let mut cells = HashSet::new();
    let mut requests = HashMap::new();
    for &[a, x, b, y, z, index, flags] in panels {
        if flags >> 4 != 1 || index != 1 {
            continue;
        }
        let axis = flags & 1;
        let Some(squares) = footprint([a, x, b, y, z], axis != 0) else {
            continue;
        };
        let complete = (1..=4).zip(squares).all(|(role, [a, x, b, y, z])| {
            let key = [a, x, b, y, z, 1];
            panels
                .binary_search_by(|row| row[..6].cmp(&key))
                .ok()
                .and_then(|i| panels.get(i))
                .is_some_and(|&[.., f]| (f & 0xf3) == (role << 4) | axis)
        });
        if !complete {
            continue;
        }
        for (role, square @ [a, _, b, _, _]) in [1, 2, 3, 4, 0, 0, 0, 0].into_iter().zip(squares) {
            if requests.insert(square, role).is_some() {
                shared.insert(square);
            }
            cells.insert([a, b]);
        }
        groups.push((squares, axis));
    }
    let mut confirmed = HashMap::new();
    let mut parts = Vec::new();
    for origin @ [a, b] in cells {
        let header = read(&map.join(format!("{a}_{b}.lotheader")))?;
        let cell = Cell::parse(&header, origin, tiles)?;
        let pack = read(&map.join(format!("world_{a}_{b}.lotpack")))?;
        cell.scan(&pack, |layers, [x, y, z]| {
            let square = [a, x, b, y, z];
            let Some(&member) = requests.get(&square) else {
                return Ok(());
            };
            if shared.contains(&square) {
                return Ok(());
            }
            parts.clear();
            let (words, []) = layers.as_chunks::<4>() else {
                return Err(invalid());
            };
            for word in words {
                let i = usize::try_from(u32::from_le_bytes(*word)).map_err(|_| invalid())?;
                parts.push(*cell.tiles.get(i).ok_or_else(invalid)?);
            }
            if let Some(fence) = sweep_stack(&parts, member) {
                confirmed.insert(square, fence);
            }
            Ok(())
        })?;
    }
    let mut eligible = Vec::new();
    for (squares, axis) in groups {
        let [root, _, _, _, second, _, _, third] = squares;
        let Some(&fence) = confirmed.get(&root) else {
            continue;
        };
        if squares
            .iter()
            .enumerate()
            .all(|(i, k)| confirmed.get(k) == Some(&(fence && i < 4)))
        {
            let flags = axis
                | (u8::from(fence) << 1)
                | (u8::from(rooms.contains(&second)) << 2)
                | (u8::from(rooms.contains(&third)) << 3);
            let [a, x, b, y, z] = root;
            eligible.push([a, x, b, y, z, flags]);
        }
    }
    Ok(eligible)
}

/// Scans the verified `media` map and creates the single-door `output`.
///
/// The optional `panel_output` stores all multipart members separately.
/// The optional `control_output` identifies reversible double doors.
///
/// # Errors
///
/// Rejects malformed inputs, existing files, writes under the game
/// installation, duplicate locations, excessive results and I/O errors.
/// Discard partial files if the write fails.
pub(super) fn run(
    media: &Path,
    output: &Path,
    panel_output: Option<&Path>,
    control_output: Option<&Path>,
) -> Result<()> {
    let media = media.canonicalize()?;
    if panel_output == Some(output)
        || control_output.is_some_and(|p| p == output || panel_output.is_none_or(|q| p == q))
    {
        return Err(invalid());
    }
    for path in [Some(output), panel_output, control_output]
        .into_iter()
        .flatten()
    {
        let parent = path.parent().ok_or_else(invalid)?.canonicalize()?;
        if parent.starts_with(media.parent().ok_or_else(invalid)?) || path.try_exists()? {
            return Err(invalid());
        }
    }
    let map = media.join("maps").join("Muldraugh, KY");
    let rooms = interiors(&map)?;
    let tiles = definitions(&media)?;
    let mut doors = Vec::new();
    let mut panels = Vec::new();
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
                if doors.len() + panels.len() >= 500_000 {
                    return Err(invalid());
                }
                if parts.iter().any(|p| p.door_panel != 0) {
                    panels.push(door);
                } else {
                    doors.push(door);
                }
            }
            Ok(())
        })?;
    }
    for rows in [&mut doors, &mut panels] {
        rows.sort_unstable();
        if rows.is_empty()
            || rows
                .windows(2)
                .any(|w| matches!(w, [a,b] if a.get(..5) == b.get(..5)))
        {
            return Err(invalid());
        }
    }
    if let Some(path) = control_output {
        let verified = controls(&map, &tiles, &panels, &rooms)?;
        File::create_new(path)?.write_all(verified.as_flattened())?;
        writeln!(io::stdout(), "double_controls\t{}", verified.len())?;
    }
    if let Some(path) = panel_output {
        File::create_new(path)?.write_all(panels.as_flattened())?;
    }
    File::create_new(output)?.write_all(doors.as_flattened())?;
    let mut out = io::stdout().lock();
    writeln!(out, "doors\t{}", doors.len())?;
    writeln!(out, "panels\t{}", panels.len())?;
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
