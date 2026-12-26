//! Offline collision masks for the complete signed-level base map.
//!
//! The optional mode validates each emitted payload through the world
//! decoder. See map-collision.md for evidence and coverage boundaries.

use super::{Cell, Input, Tile, definitions, invalid, map_audit::origins, map_order, read};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Result, Write};
use std::path::Path;

#[path = "../crates/world/src/geometry/terrain/codec.rs"]
mod codec;
use codec::*;
/// Shared bounded subset reader for the static structure index.
pub(super) use codec::{contains, subset_size};

/// Reserved unresolved terrain signature, rejected by the public lookup.
const UNKNOWN: u32 = 7 << STAIRS;

/// Every north bit directly follows its west bit in a terrain mask.
const _: () = assert!(
    NORTH == WEST * 2
        && DOOR_NORTH == DOOR_WEST * 2
        && WINDOW_NORTH == WINDOW_WEST * 2
        && HOPPABLE_NORTH == HOPPABLE_WEST * 2
        && CUT_NORTH == CUT_WEST * 2
);

/// Extra per-layer evidence needed to distinguish walls from visual cuts.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Properties {
    /// Fixed west and north colliders, including unbreakable glass.
    block: u8,
    /// Wall cuts contributed by transparent or unbreakable glass.
    cut: u8,
    /// Climbable west and north barriers.
    hop: u8,
    /// Stair role ordered by the loader's tie-breaking priority.
    stair: u8,
    /// Water on this object may be covered by a later floor.
    water: bool,
    /// Exclude blueprint objects during collision aggregation.
    blueprint: bool,
    /// The loader cannot resolve this layer to a supported placement.
    missing: bool,
}

/// Interprets sprite loading rules without assuming current object states.
impl Properties {
    /// Returns whether a structure lookup must treat this layer as unresolved.
    pub(super) fn unresolved(self) -> bool {
        self.missing
    }

    /// Marks absent definitions during local header binding.
    pub(super) fn missing() -> Self {
        Self {
            missing: true,
            ..Self::default()
        }
    }

    /// Collects collision-specific facts for one property `key`.
    pub(super) fn observe(&mut self, key: &str) {
        match key {
            "water" => self.water = true,
            "blueprint" => self.blueprint = true,
            "SlopedSurfaceDirection" => self.missing = true,
            "stairsBN" => self.stair = 1,
            "stairsBW" => self.stair = 2,
            "stairsMN" => self.stair = 3,
            "stairsMW" => self.stair = 4,
            "stairsTN" => self.stair = 5,
            "stairsTW" => self.stair = 6,
            "HoppableW" => self.hop |= 1,
            "HoppableN" => self.hop |= 2,
            "collideW" | "WallW" | "WallWTrans" => self.block |= 1,
            "collideN" | "WallN" | "WallNTrans" => self.block |= 2,
            "WallNW" | "WallNWTrans" => self.block |= 3,
            "UnbreakableWindowW" => {
                self.block |= 1;
                self.cut |= 1;
            }
            "UnbreakableWindowN" => {
                self.block |= 2;
                self.cut |= 2;
            }
            "UnbreakableWindowNW" => {
                self.block |= 3;
                self.cut |= 3;
            }
            "WindowW" => self.cut |= 1,
            "WindowN" => self.cut |= 2,
            _ => (),
        }
    }
}

/// Projects the surviving `parts` into one independent static terrain word.
///
/// # Errors
///
/// Rejects a malformed placement or a stack without an ordinal projection.
fn project(parts: &[Tile]) -> Result<u32> {
    if parts.iter().any(|p| p.collision.missing) {
        return Ok(UNKNOWN);
    }
    let order = if parts.len() != 1 || parts.first().is_some_and(|p| p.decoration || p.order.tree) {
        Some(map_order::resolve(parts).ok_or_else(invalid)?)
    } else {
        None
    };
    let mut terrain = 0;
    let (mut rigid, mut climb, mut stairs) = (0u8, 0u8, 0u8);
    let mut water = None;
    let mut last_land = None;
    let mut other_transparent = false;
    for (i, p) in parts.iter().enumerate() {
        let rank = match &order {
            None => 0,
            Some(o) => match o.ordinal(i) {
                Some(r) => r,
                None => continue,
            },
        };
        let c = p.collision;
        if c.blueprint {
            continue;
        }
        if p.floor {
            terrain |= FLOOR;
        }
        if c.water {
            water = Some(rank);
        } else {
            if p.floor {
                last_land = Some(rank);
            }
            other_transparent |= p.solid_trans;
        }
        if p.solid {
            terrain |= SOLID;
        }
        if p.solid_trans {
            terrain |= SOLID_TRANS;
        }
        if p.order.tree {
            terrain |= TREE;
        }
        if p.southeast {
            terrain |= SOUTHEAST;
        }
        stairs = stairs.max(c.stair);
        let glass = p.pane | p.frame;
        let hop = c.hop & !p.frame;
        let fixed = c.block & !p.door & !glass;
        let cuts = if p.southeast {
            0
        } else {
            (p.walls | c.cut) & !(p.door_wall | p.door)
        };
        terrain |= (u32::from(p.door) * DOOR_WEST)
            | (u32::from(glass) * WINDOW_WEST)
            | (u32::from(cuts) * CUT_WEST);
        climb |= hop;
        rigid |= (fixed & !hop) | p.frame;
        terrain |= u32::from(fixed & !hop) * WEST;
    }
    if water.is_some() && last_land > water && !other_transparent {
        terrain &= !SOLID_TRANS;
    }
    if water.is_some() && terrain & SOLID_TRANS != 0 {
        terrain |= WATER;
    }
    if stairs != 0 {
        terrain |= FLOOR | (u32::from(stairs) << STAIRS);
    }
    // The dynamic leaf owns its climbable collision even when shut.
    let dynamic = u8::try_from((terrain / DOOR_WEST) & 3).map_err(|_| invalid())?;
    terrain |= u32::from(climb & !rigid & !dynamic) * HOPPABLE_WEST;
    Ok(terrain)
}

/// Checks that `parts` lose only the edge and its cut when the wall on
/// the specified `north` axis is removed, leaving a clear floor.
///
/// # Errors
///
/// Rejects an unprojectable stack or missing floor.
pub(super) fn removable(parts: &[Tile], north: bool) -> Result<bool> {
    let edge = if north {
        NORTH | CUT_NORTH
    } else {
        WEST | CUT_WEST
    };
    Ok(project(parts)? == FLOOR | edge && project(parts.get(..1).ok_or_else(invalid)?)? == FLOOR)
}

/// Checks `square` in the embedded-style `terrain` for a bare floor and
/// optionally one attached wall on the specified `north` axis.
pub(super) fn supported(terrain: &[u8], square: [i32; 3], north: Option<bool>) -> bool {
    let target = FLOOR
        | match north {
            None => 0,
            Some(false) => WEST | CUT_WEST,
            Some(true) => NORTH | CUT_NORTH,
        };
    lookup(terrain, square).is_some_and(|mask| mask & !VEHICLE_GARAGE == target)
}

/// Local (x, y, signed z byte) to mutable furniture kind.
type Furniture = HashMap<[u8; 2], Vec<[u8; 4]>>;

/// Reads supported furniture origins and empty placement sites in `data`.
///
/// # Errors
///
/// Rejects invalid lengths, unordered keys, unknown types and read failures.
fn furniture(data: &Path) -> Result<Furniture> {
    let bytes = read(&data.join("cartons.bin"))?;
    let (rows, []) = bytes.as_chunks::<6>() else {
        return Err(invalid());
    };
    let mut furniture = Furniture::new();
    if rows.is_empty() || !rows.is_sorted() {
        return Err(invalid());
    }
    for &[a, x, b, y, z, k] in rows {
        if k > 15 {
            return Err(invalid());
        }
        furniture.entry([a, b]).or_default().push([x, y, z, k]);
    }
    Ok(furniture)
}

/// Identifies the garage room predicate across source cell boundaries.
///
/// `origins` lists the checked header pairs in `map`. A conflicting ordinary
/// room makes the adjustment ineligible, regardless of iteration order.
///
/// # Errors
///
/// Rejects malformed or oversized room data and invalid coordinates.
fn garages(map: &Path, origins: &[[u8; 2]]) -> Result<HashSet<[u8; 5]>> {
    let mut garages = HashSet::new();
    let mut others = Vec::new();
    let mut remaining = 16_777_216usize;
    for &[a, b] in origins {
        let data = read(&map.join(format!("{a}_{b}.lotheader")))?;
        let mut r = Input(&data);
        r.header(b"LOTH")?;
        for _ in 0..r.count(65536)? {
            r.line()?;
        }
        r.take(16)?;
        for _ in 0..r.count(65536)? {
            let name = r.line()?;
            let z = i8::try_from(r.int()?).map_err(|_| invalid())?.to_be_bytes()[0];
            for _ in 0..r.count(65536)? {
                let x = (i32::from(a) * 256)
                    .checked_add(r.int()?)
                    .ok_or_else(invalid)?;
                let y = (i32::from(b) * 256)
                    .checked_add(r.int()?)
                    .ok_or_else(invalid)?;
                let w = r.count(78 * 256)?;
                let h = r.count(63 * 256)?;
                remaining = remaining.checked_sub(w * h).ok_or_else(invalid)?;
                if name.eq_ignore_ascii_case("emptyoutside") {
                    continue;
                }
                let (x, y) = (
                    usize::try_from(x).map_err(|_| invalid())?,
                    usize::try_from(y).map_err(|_| invalid())?,
                );
                if x + w > 78 * 256 || y + h > 63 * 256 {
                    return Err(invalid());
                }
                if !name.contains("garagestorage") {
                    others.push((x, y, w, h, z));
                    continue;
                }
                for xx in x..x + w {
                    let [a, u] = u16::try_from(xx).map_err(|_| invalid())?.to_be_bytes();
                    for yy in y..y + h {
                        let [b, v] = u16::try_from(yy).map_err(|_| invalid())?.to_be_bytes();
                        garages.insert([a, u, b, v, z]);
                    }
                }
            }
            let n = r.count(65536)?;
            r.take(n * 12)?;
        }
    }
    for (x, y, w, h, z) in others {
        for xx in x..x + w {
            let [a, u] = u16::try_from(xx).map_err(|_| invalid())?.to_be_bytes();
            for yy in y..y + h {
                let [b, v] = u16::try_from(yy).map_err(|_| invalid())?.to_be_bytes();
                garages.remove(&[a, u, b, v, z]);
            }
        }
    }
    Ok(garages)
}

/// X-major terrain masks for one eight-by-eight chunk.
type Chunk = [u32; 64];

/// Shared terrain words assigned by first mixed occurrence.
#[derive(Default)]
struct Dictionary(
    /// Full terrain word to its first assigned one-byte slot.
    HashMap<u32, u8>,
);

/// Interns common values and stores rare words inline without truncating them.
impl Dictionary {
    /// Returns one compact ID for each member of `palette`, or absence
    /// when at least one must remain a full three-byte literal.
    fn intern(&mut self, palette: &[u32], ids: &mut [u8; 64]) -> bool {
        for (out, &word) in ids.iter_mut().zip(palette) {
            if let Some(&v) = self.0.get(&word) {
                *out = v;
                continue;
            }
            let Ok(id) = u8::try_from(self.0.len()) else {
                return false;
            };
            self.0.insert(word, id);
            *out = id;
        }
        true
    }

    /// Writes each interned terrain word at its own position in `table`.
    ///
    /// # Errors
    ///
    /// Rejects an incomplete table buffer.
    fn write(&self, table: &mut [u8]) -> Result<()> {
        for (&word, &id) in &self.0 {
            let at = usize::from(id) * 3;
            table
                .get_mut(at..at + 3)
                .ok_or_else(invalid)?
                .copy_from_slice(&word.to_le_bytes()[..3]);
        }
        Ok(())
    }
}

/// Encodes the set positions of `mask` in `buf` using population `limit`.
///
/// Returns 20 for a literal mask. Otherwise the payload contains the rank
/// of the original set within subsets of the returned population.
///
/// # Errors
///
/// Rejects an invalid population or extraction outside the coefficient table.
pub(super) fn subset(buf: &mut Vec<u8>, mut mask: u64, limit: u8) -> Result<u8> {
    if mask.count_ones() > u32::from(limit) {
        buf.extend(mask.to_le_bytes());
        return Ok(20);
    }
    let mut n = 0u8;
    let mut rank = 0u64;
    while mask != 0 {
        let pos = usize::try_from(mask.trailing_zeros()).map_err(|_| invalid())?;
        n += 1;
        rank += COMBINATIONS
            .get(pos)
            .and_then(|row| row.get(usize::from(n)))
            .ok_or_else(invalid)?;
        mask &= mask - 1;
    }
    let len = subset_size(n).ok_or_else(invalid)?;
    buf.extend(rank.to_le_bytes().get(..len).ok_or_else(invalid)?);
    Ok(n)
}

/// Encodes `chunk` into `buf` using `dictionary`, returning its one-byte descriptor.
///
/// # Errors
///
/// Rejects a payload outside the representable range.
fn encode(chunk: &Chunk, buf: &mut Vec<u8>, dictionary: &mut Dictionary) -> Result<u8> {
    buf.clear();
    let mut hard = 0u64;
    let mut soft = 0u64;
    let mut forest = true;
    for (i, &word) in chunk.iter().enumerate() {
        if word == COMMON[2] {
            hard |= 1u64 << i;
        } else if word == COMMON[3] {
            soft |= 1u64 << i;
        } else if word != FLOOR {
            forest = false;
            break;
        }
    }
    if forest {
        let sparse = u64::count_ones(!hard);
        match (hard, soft) {
            (0, 0) => return Ok(1),
            (u64::MAX, 0) => return Ok(2),
            (0, u64::MAX) => return Ok(3),
            (0, _) => return Ok(24 + subset(buf, soft, 19)?),
            (_, 0) if sparse < 20 => return Ok(44 + subset(buf, !hard, 19)?),
            (_, 0) => return Ok(4 + subset(buf, hard, 19)?),
            _ => {
                let mut sets = Vec::with_capacity(16);
                let a = subset(&mut sets, hard, 15)?.min(16) - 1;
                let b = subset(&mut sets, soft, 15)?.min(16) - 1;
                buf.extend([0, (a << 4) | b]);
                buf.extend(sets);
                return Ok(63 + u8::try_from(buf.len()).map_err(|_| invalid())?);
            }
        }
    }
    if chunk.iter().all(|&v| v == 0) {
        return Ok(0);
    }
    if chunk.iter().all(|&v| v == COMMON[4]) {
        return Ok(4);
    }
    let mut palette = [0u32; 64];
    let mut codes = [0u8; 64];
    let mut counts = [0usize; 5];
    let mut length = 0usize;
    for (dest, &word) in codes.iter_mut().zip(chunk) {
        if let Some(pos) = COMMON.iter().position(|&item| item == word) {
            *counts.get_mut(pos).ok_or_else(invalid)? += 1;
        }
        let current = palette.get(..length).ok_or_else(invalid)?;
        let slot = if let Some(index) = current.iter().position(|v| *v == word) {
            index
        } else {
            *palette.get_mut(length).ok_or_else(invalid)? = word;
            length += 1;
            length - 1
        };
        *dest = u8::try_from(slot).map_err(|_| invalid())?;
    }
    let (base, &frequency) = counts
        .iter()
        .enumerate()
        .max_by_key(|(_, n)| *n)
        .ok_or_else(invalid)?;
    let active = palette.get(..length).ok_or_else(invalid)?;
    let mut ids = [0u8; 64];
    let compact = dictionary.intern(active, &mut ids);
    let flag = if compact { 64 } else { 0 };
    let stride = if compact { 1 } else { 3 };
    let sparse = 1 + (stride + 1) * (64 - frequency);
    let width = (length - 1).checked_ilog2().map_or(0, |n| n + 1);
    let bits = usize::try_from(width).map_err(|_| invalid())?;
    let packed = if length <= 32 {
        1 + length * stride + bits * 8
    } else {
        usize::MAX
    };
    if sparse < packed && sparse < 192 {
        buf.push(128 + flag + u8::try_from(base).map_err(|_| invalid())?);
        for ((i, &word), id) in (0u8..).zip(chunk).zip(codes) {
            if Some(&word) != COMMON.get(base) {
                buf.push(i);
                if compact {
                    buf.push(*ids.get(usize::from(id)).ok_or_else(invalid)?);
                } else {
                    buf.extend(&word.to_le_bytes()[..3]);
                }
            }
        }
    } else if packed < 192 {
        buf.push(flag + u8::try_from(length).map_err(|_| invalid())?);
        if compact {
            buf.extend(ids.get(..length).ok_or_else(invalid)?);
        } else {
            for word in active {
                buf.extend(&word.to_le_bytes()[..3]);
            }
        }
        for eight in codes.as_chunks::<8>().0 {
            let group = eight
                .iter()
                .rev()
                .fold(0u64, |acc, &v| (acc << bits) | u64::from(v));
            buf.extend(group.to_le_bytes().get(..bits).ok_or_else(invalid)?);
        }
    } else {
        for word in chunk {
            buf.extend(&word.to_le_bytes()[..3]);
        }
    }
    if buf.len() > 192 {
        return Err(invalid());
    }
    Ok(63 + u8::try_from(buf.len()).map_err(|_| invalid())?)
}

/// Stores a checked absolute `offset` in directory `slot` of `output` starting at `start`.
///
/// # Errors
///
/// Rejects an out-of-bounds destination or oversized file.
fn put(output: &mut [u8], start: usize, slot: usize, offset: usize) -> Result<()> {
    let dst = output
        .get_mut(start + slot * 4..)
        .and_then(|b| b.first_chunk_mut::<4>())
        .ok_or_else(invalid)?;
    *dst = u32::try_from(offset).map_err(|_| invalid())?.to_le_bytes();
    Ok(())
}

/// Encodes all checked `planes` for `cell`.
///
/// Extends the shared `dictionary` with newly encountered terrain words,
/// then checks chunks against the production reader as they enter `output`.
///
/// # Errors
///
/// Rejects an invalid offset, incomplete plane, unsupported chunk or round-trip mismatch.
fn pack(
    cell: &Cell,
    planes: &[Chunk],
    output: &mut Vec<u8>,
    dictionary: &mut Dictionary,
) -> Result<()> {
    let [a, b] = cell.origin.map(usize::from);
    let location = output.len();
    put(output, 4, a * CELLS[1] + b, location)?;
    let (levels, []) = planes.as_chunks::<1024>() else {
        return Err(invalid());
    };
    output.push(i8::try_from(cell.min).map_err(|_| invalid())?.to_be_bytes()[0]);
    output.push(u8::try_from(levels.len()).map_err(|_| invalid())?);
    let directory = output.len();
    output.resize(directory + levels.len() * 4, 0);
    let mut body = Vec::with_capacity(192);
    for (level, plane) in levels.iter().enumerate() {
        let index = output.len();
        put(output, directory, level, index)?;
        output.resize(index + 32 * 4, 0);
        for (row, strip) in plane.as_chunks::<32>().0.iter().enumerate() {
            let mut start = output.len();
            output.resize(start + 32, 0);
            for (col, chunk) in strip.iter().enumerate() {
                let before = dictionary.0.len();
                let code = encode(chunk, &mut body, dictionary)?;
                if before != dictionary.0.len() {
                    dictionary.write(
                        output
                            .get_mut(TABLE..TABLE + TABLE_BYTES)
                            .ok_or_else(invalid)?,
                    )?;
                }
                *output.get_mut(start + col).ok_or_else(invalid)? = code;
                output.extend(&body);
                if code < 5 {
                    let &common = COMMON.get(usize::from(code)).ok_or_else(invalid)?;
                    if chunk.iter().any(|&v| v != common) {
                        return Err(invalid());
                    }
                } else {
                    for (slot, &word) in (0u8..).zip(chunk) {
                        if codec::chunk(
                            output.get(TABLE..TABLE + TABLE_BYTES).ok_or_else(invalid)?,
                            code,
                            &body,
                            slot,
                        ) != Some(word)
                        {
                            return Err(invalid());
                        }
                    }
                }
            }
            if let Some((&code, tail)) = output.get(start..).and_then(|row| row.split_first())
                && code < 5
                && tail.iter().all(|&b| b == code)
            {
                output.truncate(start);
                start = usize::from(code);
            }
            put(output, index, row, start)?;
        }
        let z = cell.min + i32::try_from(level).map_err(|_| invalid())?;
        for (n, chunk) in plane.iter().enumerate() {
            let x = i32::try_from(a * 256 + n / 32 * 8).map_err(|_| invalid())?;
            let y = i32::try_from(b * 256 + n % 32 * 8).map_err(|_| invalid())?;
            if lookup(output, [x, y, z]) != chunk.first().copied()
                || lookup(output, [x + 7, y + 7, z]) != chunk.last().copied()
            {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

/// Resolves a cell-local `position` in the bounded `planes` starting at `min`.
fn at(planes: &mut [Chunk], min: i32, [x, y, z]: [u8; 3]) -> Option<&mut u32> {
    let level = usize::try_from(i32::from(i8::from_be_bytes([z])) - min).ok()?;
    let (u, v) = (usize::from(x), usize::from(y));
    let chunk = planes.get_mut(level * 1024 + u / 8 * 32 + v / 8)?;
    chunk.get_mut(u % 8 * 8 + v % 8)
}

/// Scans `media`, cross-checks the furniture list and cells in `data` and
/// exclusively creates the packed terrain at `output` outside the game.
///
/// # Errors
///
/// Rejects a malformed source, mismatch with the existing catalogue, invalid
/// destination, decoding discrepancy or I/O error. Discard partial writes.
pub(super) fn run(media: &Path, data: &Path, output: &Path) -> Result<()> {
    let media = media.canonicalize()?;
    if output
        .parent()
        .ok_or_else(invalid)?
        .canonicalize()?
        .starts_with(media.parent().ok_or_else(invalid)?)
        || output.try_exists()?
    {
        return Err(invalid());
    }
    let map = media.join("maps").join("Muldraugh, KY");
    let cells = origins(&map, Some(&read(&data.join("cells.bin"))?))?;
    let tiles = definitions(&media)?;
    let garage = garages(&map, &cells)?;
    let mut rooms = HashMap::<_, Vec<_>>::new();
    for [a, x, b, y, z] in garage {
        rooms.entry([a, b]).or_default().push([x, y, z]);
    }
    let mut furniture = furniture(data)?;
    let mut bytes = Vec::new();
    bytes.extend(FORMAT);
    bytes.resize(TABLE + TABLE_BYTES, 0);
    let mut dictionary = Dictionary::default();
    let mut totals = [0u64; 21];
    let mut layers = Vec::new();
    let mut floors = 0usize;
    for origin @ [a, b] in cells {
        let header = read(&map.join(format!("{a}_{b}.lotheader")))?;
        let cell = Cell::parse(&header, origin, &tiles)?;
        let raw = read(&map.join(format!("world_{a}_{b}.lotpack")))?;
        let mut planes = vec![[0u32; 64]; cell.count * 16];
        floors += cell.count / 64;
        cell.scan(&raw, |stack, pos| {
            let (words, []) = stack.as_chunks::<4>() else {
                return Err(invalid());
            };
            layers.clear();
            for w in words {
                let i = usize::try_from(u32::from_le_bytes(*w)).map_err(|_| invalid())?;
                layers.push(*cell.tiles.get(i).ok_or_else(invalid)?);
            }
            *at(&mut planes, cell.min, pos).ok_or_else(invalid)? = project(&layers)?;
            Ok(())
        })?;
        for [x, y, z, kind] in furniture.remove(&origin).into_iter().flatten() {
            let tile = at(&mut planes, cell.min, [x, y, z]).ok_or_else(invalid)?;
            if *tile & (FLOOR | MOVABLE | SOLID) != FLOOR
                || (*tile & SOLID_TRANS != 0) != (1..=11).contains(&kind)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "furniture collision mismatch",
                ));
            }
            *tile = (*tile & !SOLID_TRANS) | MOVABLE;
        }
        for pos in rooms.remove(&origin).into_iter().flatten() {
            if let Some(tile) = at(&mut planes, cell.min, pos)
                && *tile != UNKNOWN
            {
                *tile |= VEHICLE_GARAGE;
            }
        }
        for &word in planes.as_flattened() {
            if word == UNKNOWN {
                totals[20] += 1;
                continue;
            }
            if word >> STAIRS != 0 {
                totals[18] += 1;
            }
            if word != 0 {
                totals[19] += 1;
            }
            let mut active = word & ((1 << STAIRS) - 1);
            while active != 0 {
                let i = usize::try_from(active.trailing_zeros()).map_err(|_| invalid())?;
                *totals.get_mut(i).ok_or_else(invalid)? += 1;
                active &= active - 1;
            }
        }
        pack(&cell, &planes, &mut bytes, &mut dictionary)?;
    }
    if !furniture.is_empty() || !rooms.is_empty() {
        return Err(invalid());
    }
    File::create_new(output)?.write_all(&bytes)?;
    let mut out = io::stdout().lock();
    writeln!(out, "bytes\t{}\ncell_floors\t{floors}", bytes.len())?;
    for (name, total) in [
        "floor",
        "solid",
        "solid_trans",
        "water",
        "tree",
        "west",
        "north",
        "southeast",
        "door_west",
        "door_north",
        "window_west",
        "window_north",
        "hoppable_west",
        "hoppable_north",
        "movable",
        "vehicle_garage",
        "cut_west",
        "cut_north",
        "stairs",
        "nonempty",
        "unknown",
    ]
    .into_iter()
    .zip(totals)
    {
        writeln!(out, "{name}\t{total}")?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/map_collision.rs"]
mod tests;
