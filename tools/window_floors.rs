//! Additional ordinary and permanent pane addresses from the signed cell layers.
//!
//! The first pass resolves the square-local ordinal. The second visits
//! only relevant packs to classify the two same-floor surfaces, including
//! a possible neighboring cell. No tile names or artwork leave the scanner.

use super::{Cell, Tile, definitions, invalid, map_order, read};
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

/// Binds damage variants in `tiles` to the corresponding closed sprite.
///
/// The removed variant has precedence over shattered glass. A signed
/// displacement is relative to the source suffix in the same sheet.
///
/// # Errors
///
/// Rejects an invalid suffix or conflicting edge directions at a single
/// damage variant. No map data is written by this step.
pub(super) fn prepare(tiles: &mut HashMap<String, Tile>) -> Result<()> {
    let mut variants = HashMap::<String, Tile>::new();
    let mut invalid_offsets = Vec::new();
    let mut bases: Vec<_> = tiles.iter().filter(|(_, t)| t.pane != 0).collect();
    bases.sort_unstable_by_key(|(name, _)| *name);
    for (name, original) in bases {
        let (sheet, suffix) = name.rsplit_once('_').ok_or_else(invalid)?;
        let index = suffix.parse::<i32>().map_err(|_| invalid())?;
        for (offset, state) in [
            (original.window_smashed_offset, 1),
            (original.window_removed_offset, 2),
            (original.window_open_offset, 0),
        ] {
            if offset == 0 {
                continue;
            }
            let target = index.checked_add(i32::from(offset)).ok_or_else(invalid)?;
            let id = format!("{sheet}_{target}");
            if !tiles.contains_key(&id) {
                invalid_offsets.push((name.clone(), state));
                continue;
            }
            if state == 0 {
                continue;
            }
            let mut mapped = *original;
            mapped.window_damage = state;
            mapped.smashable = false;
            mapped.opens = false;
            if let Some(other) = variants.get(&id) {
                if other.window_damage > state {
                    continue;
                }
                if other.window_damage == state {
                    if other.pane != mapped.pane {
                        return Err(invalid());
                    }
                    continue;
                }
            }
            variants.insert(id, mapped);
        }
    }
    for (name, state) in invalid_offsets {
        let tile = tiles.get_mut(&name).ok_or_else(invalid)?;
        match state {
            0 => tile.window_open_offset = 0,
            1 => tile.window_smashed_offset = 0,
            _ => tile.window_removed_offset = 0,
        }
    }
    for (target, mut variant) in variants {
        if let Some(tile) = tiles.get_mut(&target) {
            variant.storage_prior = super::map_storage::prior(tile);
            *tile = variant;
        }
    }
    Ok(())
}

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
    /// State before player actions, with zero denoting a usable intact model.
    state: u8,
}

/// Resolves a tile layer `word` in the current `cell` or reports absence.
fn tile<'a>(cell: &'a Cell, word: &[u8; 4]) -> Option<&'a Tile> {
    cell.tiles
        .get(usize::try_from(u32::from_le_bytes(*word)).ok()?)
}

/// Decodes the bounded tile ordinals in `layers` against the current `cell`.
///
/// # Errors
///
/// Rejects partial records, oversized stacks and unknown layer indices.
fn stack(cell: &Cell, layers: &[u8]) -> Result<Vec<Tile>> {
    let (words, []) = layers.as_chunks::<4>() else {
        return Err(invalid());
    };
    if words.len() > usize::from(u8::MAX) {
        return Err(invalid());
    }
    words
        .iter()
        .map(|word| tile(cell, word).copied().ok_or_else(invalid))
        .collect()
}

/// Checks if the sprite `pane` creates a real window before any decoration handling.
fn is_window(pane: &Tile) -> bool {
    matches!(pane.pane, 1 | 2) && pane.door == 0 && !pane.switch && pane.drape == 0 && !pane.curtain
}

/// Finds all window ordinals at `position` in `cell` from the original `layers`.
///
/// Skips allocation for a square without panes. A separate curtain must be
/// the next independent object on the same axis. Unsupported models still
/// have an address but cannot acquire interaction rights.
///
/// # Errors
///
/// Rejects malformed indices, unresolved object lists and impossible map edges.
fn candidates(cell: &Cell, position: Local, layers: &[u8]) -> Result<Vec<Candidate>> {
    if !layers
        .as_chunks::<4>()
        .0
        .iter()
        .any(|w| tile(cell, w).is_some_and(is_window))
    {
        return Ok(Vec::new());
    }
    let parts = stack(cell, layers)?;
    let order = map_order::resolve(&parts).ok_or_else(invalid)?;
    let [a, b] = cell.origin;
    let [x, y, z] = position;
    let host = [a, x, b, y, z];
    let mut found = Vec::new();
    for (layer, part) in parts.iter().enumerate().filter(|(_, t)| is_window(t)) {
        let ordinal = order.ordinal(layer).ok_or_else(invalid)?;
        let axis = part.pane;
        let mut other = host;
        if axis == 1 {
            [other[0], other[1]] = u16::from_be_bytes([a, x])
                .checked_sub(1)
                .ok_or_else(invalid)?
                .to_be_bytes();
        } else {
            [other[2], other[3]] = u16::from_be_bytes([b, y])
                .checked_sub(1)
                .ok_or_else(invalid)?
                .to_be_bytes();
        }
        let protected = part.window_invincible
            || parts.iter().enumerate().any(|(i, t)| {
                t.window_invincible
                    && (t.frame | t.walls | t.pane | t.glass_wall) & axis != 0
                    && order.ordinal(i).is_some()
            });
        let state = if part.window_damage != 0 {
            part.window_damage
        } else if protected {
            3
        } else if part.window_smashed_offset == 0 {
            4
        } else {
            0
        };
        let operable = state == 0 && part.closed && part.window_open_offset != 0 && !part.permanent;
        let attached = operable
            && parts.get(layer + 1).is_some_and(|p| {
                order.ordinal(layer + 1) == ordinal.checked_add(1)
                    && p.drape == axis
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
        found.push(Candidate {
            host,
            other,
            ordinal,
            kind: axis | (u8::from(operable) << 6) | (u8::from(attached) << 7),
            state,
        });
    }
    Ok(found)
}

/// Direction-independent surface predicates for a square next to a real window.
#[derive(Clone, Copy, Default)]
struct Surface {
    /// A player can stand on this side of the window.
    stand: bool,
    /// Loose glass can be placed here after a strike from the other side.
    glass: bool,
}

/// Resolves `layers` in `cell` after attachments, replacements and skipped trees.
///
/// Requires a floor or stairs before authorizing a stance on furniture.
/// Solid-transparent furniture at the window can support the character
/// without meeting the independent `isFree(false)` landing rule.
///
/// # Errors
///
/// Rejects an unresolved layer or an invalid stack.
fn surface(cell: &Cell, layers: &[u8]) -> Result<Surface> {
    let parts = stack(cell, layers)?;
    let order = map_order::resolve(&parts).ok_or_else(invalid)?;
    let mut floor = false;
    let mut stairs = false;
    let mut solid = false;
    let mut furniture = false;
    let mut tree = false;
    for (layer, part) in parts.iter().enumerate() {
        if order.ordinal(layer).is_none() {
            continue;
        }
        floor |= part.floor;
        stairs |= part.window_stairs;
        solid |= part.solid;
        furniture |= part.solid_trans;
        tree |= part.order.tree;
    }
    Ok(Surface {
        stand: (floor || stairs) && !solid && !tree,
        glass: stairs || (floor && !solid && !furniture && !tree),
    })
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
    for tile in tiles.values() {
        if let Some(kind) = tile.variant()
            && (tile.solid || tile.solid_trans != (kind <= 11))
        {
            return Err(invalid());
        }
    }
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
            for mut window in candidates(&cell, position, layers)? {
                if known.contains(&window.host) {
                    continue;
                }
                if furniture.contains(&window.host) {
                    return Err(invalid());
                }
                if window.state == 0 && furniture.contains(&window.other) {
                    window.state = 5;
                }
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
                (Surface::default(), rooms.contains(&[a, x, b, y, z])),
            );
        }
        cell.scan(&pack, |layers, position @ [x, y, z]| {
            if positions.contains(&position) {
                surfaces.get_mut(&[a, x, b, y, z]).ok_or_else(invalid)?.0 = surface(&cell, layers)?;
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
        mut state,
    } in pending
    {
        let &(h, inside) = surfaces.get(&host).ok_or_else(invalid)?;
        let (o, neighbor) = surfaces.get(&other).copied().unwrap_or_else(|| {
            if state == 0 {
                state = 6;
            }
            (Surface::default(), false)
        });
        let [a, x, b, y, z] = host;
        if state == 5 && !o.stand {
            return Err(invalid());
        }
        let flags = if matches!(state, 0 | 5) {
            kind | (u8::from(h.stand) << 2)
                | (u8::from(o.stand) << 3)
                | (u8::from(inside) << 4)
                | (u8::from(neighbor) << 5)
        } else {
            kind & 3
        };
        let metadata =
            (state << 2) | u8::from(h.stand && !h.glass) | (u8::from(o.stand && !o.glass) << 1);
        records.push([a, x, b, y, z, ordinal, flags, metadata]);
    }
    records.sort_unstable();
    // At most one managed opening per host is representable by
    // the existing control table. Fixed panes have independent impacts.
    let mut managed = HashSet::new();
    if records
        .iter()
        .any(|&[a, x, b, y, z, _, flags, _]| flags & 64 != 0 && !managed.insert([a, x, b, y, z]))
        || records
            .windows(2)
            .any(|p| matches!(p,[a,b] if a.get(..6)==b.get(..6)))
    {
        return Err(invalid());
    }
    File::create_new(output)?.write_all(records.as_flattened())?;
    writeln!(io::stdout(), "{} supplemental windows", records.len())
}

#[cfg(test)]
#[path = "tests/window_floors.rs"]
mod tests;
