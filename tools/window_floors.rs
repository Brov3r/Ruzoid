//! Additional ordinary and permanent pane addresses from the signed cell layers.
//!
//! The first pass resolves the square-local ordinal. The second visits
//! only relevant packs to classify the two same-floor surfaces, including
//! a possible neighboring cell. No tile names or artwork leave the scanner.

use super::{Cell, Tile, definitions, invalid, read};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Result, Write},
    path::Path,
};

/// Big-endian X and Y in tiles followed by a signed floor byte.
type Address = [u8; 5];

/// Cell-local floor location. Both coordinates are in 0 through 255.
type Local = [u8; 3];

/// Updates the room bits on previously indexed ground `panes` and `facades`.
///
/// The presence of a key in `interiors` indicates an operable sprite.
/// The complete `map` supplies room rectangles crossing cell boundaries.
///
/// # Errors
///
/// Rejects invalid room metadata, coordinates and directions.
pub(super) fn ground_rooms<'a>(
    map: &Path,
    panes: impl Iterator<Item = &'a super::Pane>,
    interiors: &mut HashMap<[u8; 4], u8>,
    facades: &mut [super::Pane],
) -> Result<()> {
    let rooms = super::map_rooms::interiors(map)?;
    let bits = |[a, x, b, y, flags]: super::Pane| -> Result<u8> {
        let neighbor = match flags & 3 {
            1 if x > 0 => [a, x - 1, b, y, 0],
            2 if y > 0 => [a, x, b, y - 1, 0],
            _ => return Err(invalid()),
        };
        Ok(u8::from(rooms.contains(&[a, x, b, y, 0])) | (u8::from(rooms.contains(&neighbor)) << 1))
    };
    for &site @ [a, x, b, y, _] in panes {
        if let Some(room) = interiors.get_mut(&[a, x, b, y]) {
            *room = bits(site)?;
        }
    }
    for site in facades {
        let [.., flags] = *site;
        if flags & 4 != 0 {
            site[4] = flags & 15 | bits(*site)? << 4;
        }
    }
    Ok(())
}

/// Candidate address, opposite square and compact aperture description.
struct Candidate {
    /// Full ground or elevated window address.
    host: Address,
    /// Opposite endpoint at the same elevation.
    other: Address,
    /// Position in the client's square-local object list.
    ordinal: u8,
    /// Axis in bits 0–1, ordinary operation and direct curtain in 6–7.
    kind: u8,
}

/// Resolves a tile layer `word` in the current `cell` or reports absence.
fn tile<'a>(cell: &'a Cell, word: &[u8; 4]) -> Option<&'a Tile> {
    cell.tiles
        .get(usize::try_from(u32::from_le_bytes(*word)).ok()?)
}

/// Finds one supported intact window in `layers` at local `position` in `cell`.
///
/// The presence of an actual floor affects the ordinal, independently
/// of room membership. Omit unknown insertion rules and mixed door stacks.
fn candidate(cell: &Cell, position: Local, layers: &[u8]) -> Option<Candidate> {
    let (words, []) = layers.as_chunks::<4>() else {
        return None;
    };
    let mut slot = 0_u8;
    let mut floor = false;
    let mut wall = 0;
    let mut frame = 0;
    let mut found = None;
    for (i, word) in words.iter().enumerate() {
        let part = tile(cell, word)?;
        if part.special_surface || part.door != 0 || part.door_frame != 0 || part.door_wall != 0 {
            return None;
        }
        if part.pane != 0 {
            let axis = part.pane;
            if !matches!(axis, 1 | 2)
                || !part.smashable
                || found.is_some()
                || slot > 126
                || part.blocks_glass
                || part.decoration
                || part.overlay
            {
                return None;
            }
            let fixed = part.permanent
                && !part.opens
                && !part.closed
                && part.frame == 0
                && (frame == 0 || frame == axis)
                && wall & axis == 0
                && part.attachment == 0
                && part.glass_wall == 0;
            let combined = part.frame == axis && frame == 0 && part.permanent && !part.opens;
            let separate =
                frame == axis && part.frame == 0 && part.closed && part.attachment == axis;
            if !combined && !separate && !fixed {
                return None;
            }
            let operable = separate && part.opens && !part.permanent;
            let attached = operable
                && words
                    .get(i + 1)
                    .and_then(|next| tile(cell, next))
                    .is_some_and(|p| {
                        p.drape == axis
                            && p.attachment == axis
                            && p.window_object
                            && p.movable
                            && !p.skip
                            && !p.decoration
                            && !p.overlay
                            && !p.blocks_glass
                            && !p.special_surface
                            && !p.countertop
                            && !p.switch
                    });
            found = Some((
                slot,
                axis | (u8::from(operable) << 6) | (u8::from(attached) << 7),
            ));
        } else if found.is_some() {
            continue;
        } else if part.frame != 0 {
            if frame != 0
                || wall & part.frame != 0
                || !matches!(part.frame, 1 | 2)
                || part.overlay
                || part.decoration
            {
                return None;
            }
            frame = part.frame;
        } else if part.skip || part.anchor || part.countertop || part.carton != 0 {
            return None;
        } else if part.decoration {
            if !floor || part.overlay || part.diamond || part.switch {
                return None;
            }
            continue;
        } else if part.overlay && !part.switch {
            if !matches!(part.attachment, 1 | 2) || part.attachment & (wall | frame) == 0 {
                return None;
            }
            continue;
        } else if part.floor {
            if floor && slot == 1 && part.plain() {
                continue;
            }
            if floor || slot != 0 || !part.diamond {
                return None;
            }
            floor = true;
        } else if matches!(part.opaque, 1 | 2)
            && part.opaque == part.walls
            && frame == 0
            && wall == 0
            && !part.opening
            && !part.blocks_glass
            && !part.movable
        {
            wall = part.opaque;
        } else if part.walls != 0 || part.blocks_glass || (!part.movable && !part.attached_floor) {
            // A second wall may change frame insertion. Unidentified
            // scenery can also disappear during client object creation.
            return None;
        }
        slot = slot.checked_add(1)?;
    }
    let (ordinal, kind) = found?;
    let [a, b] = cell.origin;
    let [x, y, z] = position;
    let host = [a, x, b, y, z];
    let mut other = host;
    if kind & 3 == 1 {
        [other[0], other[1]] = u16::from_be_bytes([a, x]).checked_sub(1)?.to_be_bytes();
    } else {
        [other[2], other[3]] = u16::from_be_bytes([b, y]).checked_sub(1)?.to_be_bytes();
    }
    Some(Candidate {
        host,
        other,
        ordinal,
        kind,
    })
}

/// Checks a complete same-story landing stack from `cell`.
///
/// A clear surface needs a solid floor. A known obstruction or a void
/// returns false, whereas an exceptional or unresolved surface yields none.
fn clear(cell: &Cell, layers: &[u8]) -> Option<bool> {
    let (words, []) = layers.as_chunks::<4>() else {
        return None;
    };
    let mut floor = false;
    let mut blocked = false;
    for word in words {
        let p = tile(cell, word)?;
        if p.special_surface || (p.skip && p.frame == 0 && p.pane == 0) {
            return None;
        }
        floor |= p.floor;
        blocked |= p.blocks_glass;
    }
    Some(floor && !blocked)
}

/// Loads a full cell and its layers by `origin` using verified `tiles` and `map`.
///
/// # Errors
///
/// Propagates missing, malformed or oversized cell inputs.
fn source(
    map: &Path,
    tiles: &HashMap<String, Tile>,
    origin @ [a, b]: [u8; 2],
) -> Result<(Cell, Vec<u8>)> {
    let header = read(&map.join(format!("{a}_{b}.lotheader")))?;
    let cell = Cell::parse(&header, origin, tiles)?;
    let pack = read(&map.join(format!("world_{a}_{b}.lotpack")))?;
    Ok((cell, pack))
}

/// Scans Build 42.23.0 `media` excluding earlier `data` addresses and writes `output` once.
///
/// # Errors
///
/// Rejects missing or malformed indices, repeated cells, excessive input,
/// existing outputs and writes beneath the installation. A write failure
/// may leave a partial output. Do not distribute a failed scan.
pub(super) fn run(media: &Path, data: &Path, output: &Path) -> Result<()> {
    let media = media.canonicalize()?;
    let parent = output.parent().ok_or_else(invalid)?.canonicalize()?;
    if parent.starts_with(media.parent().ok_or_else(invalid)?) || output.try_exists()? {
        return Err(invalid());
    }
    let mut known = HashSet::new();
    for name in ["windows.bin", "pane-sides.bin", "facade-panes.bin"] {
        let bytes = read(&data.join(name))?;
        let (records, []) = bytes.as_chunks::<5>() else {
            return Err(invalid());
        };
        for &[a, x, b, y, _] in records {
            if !known.insert([a, x, b, y, 0]) {
                return Err(invalid());
            }
        }
    }
    let mut furniture = HashSet::new();
    let bytes = read(&data.join("cartons.bin"))?;
    let (sites, []) = bytes.as_chunks::<6>() else {
        return Err(invalid());
    };
    for &[a, x, b, y, z, _] in sites {
        furniture.insert([a, x, b, y, z]);
    }
    let tiles = definitions(&media)?;
    let map = media.join("maps").join("Muldraugh, KY");
    let rooms = super::map_rooms::interiors(&map)?;
    let mut origins = HashSet::new();
    let mut pending = Vec::new();
    let mut needed: HashMap<[u8; 2], HashSet<Local>> = HashMap::new();
    for entry in fs::read_dir(&map)? {
        let path = entry?.path();
        if path.extension().is_none_or(|ext| ext != "lotheader") {
            continue;
        }
        let (a, b) = path
            .file_stem()
            .and_then(|n| n.to_str())
            .and_then(|s| s.split_once('_'))
            .ok_or_else(invalid)?;
        let origin = [
            a.parse().map_err(|_| invalid())?,
            b.parse().map_err(|_| invalid())?,
        ];
        if !origins.insert(origin) || origins.len() > 4065 {
            return Err(invalid());
        }
        let (cell, pack) = source(&map, &tiles, origin)?;
        cell.scan(&pack, |layers, position| {
            if let Some(window) = candidate(&cell, position, layers)
                && !known.contains(&window.host)
                && !furniture.contains(&window.host)
                && !furniture.contains(&window.other)
            {
                if pending.len() >= 524_288 {
                    return Err(invalid());
                }
                for [a, x, b, y, z] in [window.host, window.other] {
                    needed.entry([a, b]).or_default().insert([x, y, z]);
                }
                pending.push(window);
            }
            Ok(())
        })?;
    }
    if origins.len() != 4065 {
        return Err(invalid());
    }
    let mut surfaces = HashMap::new();
    for (origin @ [a, b], positions) in needed {
        if !origins.contains(&origin) {
            continue;
        }
        let (cell, pack) = source(&map, &tiles, origin)?;
        for &[x, y, z] in &positions {
            // An unpopulated lotpack location has no solid floor.
            surfaces.insert(
                [a, x, b, y, z],
                (Some(false), rooms.contains(&[a, x, b, y, z])),
            );
        }
        cell.scan(&pack, |layers, position @ [x, y, z]| {
            if positions.contains(&position) {
                surfaces.get_mut(&[a, x, b, y, z]).ok_or_else(invalid)?.0 = clear(&cell, layers);
            }
            Ok(())
        })?;
    }
    let mut records = Vec::new();
    for Candidate {
        host,
        other,
        ordinal,
        kind,
    } in pending
    {
        let Some(&(Some(h), inside)) = surfaces.get(&host) else {
            continue;
        };
        let Some(&(Some(o), neighbor)) = surfaces.get(&other) else {
            continue;
        };
        if !h && !o {
            continue;
        }
        let [a, x, b, y, z] = host;
        let flags = kind
            | (u8::from(h) << 2)
            | (u8::from(o) << 3)
            | (u8::from(inside) << 4)
            | (u8::from(neighbor) << 5);
        records.push([a, x, b, y, z, ordinal, flags]);
    }
    records.sort_unstable();
    if records
        .windows(2)
        .any(|p| matches!(p,[a,b] if a.get(..5)==b.get(..5)))
    {
        return Err(invalid());
    }
    File::create_new(output)?.write_all(records.as_flattened())?;
    writeln!(io::stdout(), "{} supplemental windows", records.len())
}

#[cfg(test)]
#[path = "tests/window_floors.rs"]
mod tests;
