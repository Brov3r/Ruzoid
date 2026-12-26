//! Offline initial counts and destructible single walls for Build 42.23.0.
//!
//! See map-structures.md for scope, ordered insertion and removal rules.

use super::{Cell, Tile, definitions, invalid, map_audit::origins, map_collision, map_order, read};
use map_collision::{contains, subset_size};
use std::fs::File;
use std::io::{self, Read, Result, Write};
use std::path::Path;

#[path = "../crates/world/src/geometry/structures/codec.rs"]
mod codec;
use codec::{CELLS, MAGIC, WALL_NORTH, WALL_WEST};

/// Unresolved source object that must not authorize insertion.
const UNKNOWN: u8 = 15;

/// Initial count or a two-object wall candidate for one resolved `parts` stack.
///
/// # Errors
///
/// Rejects overlong or unprojectable lists and contradictory floor evidence.
fn classify(parts: &[Tile]) -> Result<u8> {
    if parts.iter().any(|t| t.collision.unresolved()) {
        return Ok(UNKNOWN);
    }
    let order = map_order::resolve(parts).ok_or_else(invalid)?;
    let count = u8::try_from(
        (0..parts.len())
            .filter(|&i| order.ordinal(i).is_some())
            .count(),
    )
    .map_err(|_| invalid())?;
    if count > 10 {
        return Err(invalid());
    }
    if count == 1
        && parts.iter().enumerate().any(|(i, p)| {
            order.ordinal(i) == Some(0)
                && p.floor
                && (p.curtain || p.drape != 0 || p.door_swing != 0 || p.attachment != 0)
        })
    {
        return Err(invalid());
    }
    let [base, ..] = parts else {
        return Ok(count);
    };
    if count != 2
        || !base.floor
        || base.attachment != 0
        || base.door_swing != 0
        || order.ordinal(0) != Some(0)
    {
        return Ok(count);
    }
    let (index, wall) = parts
        .iter()
        .enumerate()
        .find(|(i, _)| order.ordinal(*i) == Some(1))
        .ok_or_else(invalid)?;
    if !wall.wall_type
        || wall.complex_wall
        || !matches!(wall.opaque, 1 | 2)
        || parts.iter().enumerate().any(|(i, t)| {
            i != 0
                && i != index
                && !(t.decoration
                    || (i > index
                        && t.overlay
                        && !t.attached_se
                        && (t.attachment == 0 || t.attachment == wall.opaque)))
        })
        || !map_collision::removable(parts, wall.opaque == 2)?
    {
        return Ok(count);
    }
    Ok(if wall.opaque == 2 {
        WALL_NORTH
    } else {
        WALL_WEST
    })
}

/// Appends adjacent pairs of four-bit `values` to `out`.
fn nibbles(out: &mut Vec<u8>, values: &[u8]) {
    let (pairs, rest) = values.as_chunks::<2>();
    out.extend(pairs.iter().map(|[a, b]| a | (b << 4)));
    out.extend(rest);
}

/// Encodes 64 original `values` into an initially empty `out` and returns
/// a descriptor for random access.
///
/// # Errors
///
/// Rejects invalid values and lengths beyond the compact opcode ranges.
fn encode(values: &[u8; 64], out: &mut Vec<u8>) -> Result<u8> {
    let mut masks = [0u64; 3];
    for (pos, &value) in values.iter().enumerate() {
        if let Some(set) = masks.get_mut(usize::from(value)) {
            *set |= 1 << pos;
        } else if !matches!(value, 3..=12 | UNKNOWN) {
            return Err(invalid());
        }
    }
    let (base, &mode) = masks
        .iter()
        .enumerate()
        .max_by_key(|(_, v)| v.count_ones())
        .ok_or_else(invalid)?;
    let base = u8::try_from(base).map_err(|_| invalid())?;
    if mode == u64::MAX {
        return Ok(base);
    }
    for (tag, lo, hi) in [
        (3, masks[0], masks[1]),
        (43, masks[0], masks[2]),
        (83, masks[1], masks[2]),
    ] {
        if lo | hi == u64::MAX {
            let flip = lo.count_ones() < hi.count_ones();
            let n = map_collision::subset(out, if flip { lo } else { hi }, 19)?;
            return Ok(tag + 20 * u8::from(flip) + n - 1);
        }
    }

    let changes = u8::try_from(mode.count_zeros()).map_err(|_| invalid())?;
    let escapes = !(masks[0] | masks[1] | masks[2]);
    let extra = u8::try_from(escapes.count_ones().div_ceil(2)).map_err(|_| invalid())?;
    if u16::from(changes) * 10 <= 8 * u16::from((16 + extra).min(32)) {
        let mut pairs = 0u16;
        let mut bits = 0;
        for (slot, &value) in (0u16..).zip(values) {
            if value != base {
                pairs |= (slot | (u16::from(value) << 6)) << bits;
                bits += 10;
                while bits >= 8 {
                    out.push(pairs.to_le_bytes()[0]);
                    pairs >>= 8;
                    bits -= 8;
                }
            }
        }
        if bits != 0 {
            out.push(pairs.to_le_bytes()[0]);
        }
        return Ok(123 + base * 30 + changes - 1);
    }
    if extra >= 16 {
        nibbles(out, values);
        return Ok(229);
    }
    out.extend((masks[1] | escapes).to_le_bytes());
    out.extend((masks[2] | escapes).to_le_bytes());
    let mut spare = [0u8; 64];
    let mut n = 0;
    for &value in values {
        if value > 2 {
            *spare.get_mut(n).ok_or_else(invalid)? = value;
            n += 1;
        }
    }
    nibbles(out, spare.get(..n).ok_or_else(invalid)?);
    Ok(213 + extra)
}

/// Encodes a 64-chunk `group` at the end of `out`, returning a relative
/// offset from `plane` or the value of a completely uniform group.
///
/// # Errors
///
/// Rejects overflowing offsets or a mismatch with the production decoder.
fn group(out: &mut Vec<u8>, plane: usize, group: &[[u8; 64]; 64]) -> Result<u16> {
    let mut codes = [0u8; 64];
    let mut masks = [0u64; 3];
    let mut body = Vec::with_capacity(256);
    for (id, (code, values)) in codes.iter_mut().zip(group).enumerate() {
        let from = body.len();
        *code = encode(values, &mut body)?;
        if let Some(mask) = masks.get_mut(usize::from(*code)) {
            *mask |= 1 << id;
            if values.iter().any(|v| v != code) {
                return Err(invalid());
            }
        } else {
            let bytes = body.get(from..).ok_or_else(invalid)?;
            for (slot, &v) in (0u8..).zip(values) {
                if codec::chunk(*code, bytes, slot) != Some(v) {
                    return Err(invalid());
                }
            }
        }
    }
    let (base, &mask) = masks
        .iter()
        .enumerate()
        .max_by_key(|(_, v)| v.count_ones())
        .ok_or_else(invalid)?;
    let base = u8::try_from(base).map_err(|_| invalid())?;
    if mask == u64::MAX {
        return Ok(u16::from(base));
    }
    let start =
        u16::try_from(out.len().checked_sub(plane).ok_or_else(invalid)?).map_err(|_| invalid())?;
    if mask.count_ones() > 8 {
        out.push(base);
        out.extend((!mask).to_le_bytes());
        out.extend(codes.into_iter().filter(|&code| code != base));
    } else {
        out.push(255);
        out.extend(codes);
    }
    out.extend(body);
    Ok(start)
}

/// One source plane containing sixteen groups of eight-by-eight chunks.
type Plane = [[[u8; 64]; 64]; 16];

/// Selects a source cell address `pos` in the `planes` beginning at `min`.
fn at(planes: &mut [Plane], min: i32, [x, y, z]: [u8; 3]) -> Option<&mut u8> {
    let z = usize::try_from(i32::from(i8::from_be_bytes([z])) - min).ok()?;
    let x = usize::from(x);
    let y = usize::from(y);
    let group = planes.get_mut(z)?.get_mut(x / 64 * 4 + y / 64)?;
    let chunk = group.get_mut(x / 8 % 8 * 8 + y / 8 % 8)?;
    chunk.get_mut(x % 8 * 8 + y % 8)
}

/// Writes the current end of `out` to its 32-bit pointer at `at`.
///
/// # Errors
///
/// Rejects an invalid directory or a file exceeding the address range.
fn point(out: &mut [u8], at: usize) -> Result<()> {
    let offset = u32::try_from(out.len()).map_err(|_| invalid())?;
    *out.get_mut(at..)
        .and_then(|b| b.first_chunk_mut::<4>())
        .ok_or_else(invalid)? = offset.to_le_bytes();
    Ok(())
}

/// Appends `cell` and its checked `planes` to `out` in signed level order.
///
/// # Errors
///
/// Rejects address overflow or a failed directory or group verification.
fn pack(out: &mut Vec<u8>, cell: &Cell, planes: &[Plane]) -> Result<()> {
    let [a, b] = cell.origin.map(usize::from);
    point(out, 4 + (a * CELLS[1] + b) * 4)?;
    out.push(i8::try_from(cell.min).map_err(|_| invalid())?.to_be_bytes()[0]);
    out.push(u8::try_from(planes.len()).map_err(|_| invalid())?);
    let dir = out.len();
    out.resize(dir + planes.len() * 4, 0);
    for (level, values) in planes.iter().enumerate() {
        point(out, dir + level * 4)?;
        let plane = out.len();
        out.resize(plane + 32, 0);
        let z = cell.min + i32::try_from(level).map_err(|_| invalid())?;
        for (i, block) in values.iter().enumerate() {
            let offset = group(out, plane, block)?;
            let pos = plane + i * 2;
            *out.get_mut(pos..)
                .and_then(|b| b.first_chunk_mut::<2>())
                .ok_or_else(invalid)? = offset.to_le_bytes();
            for (j, chunk) in block.iter().enumerate() {
                let x = i32::try_from(a * 256 + i / 4 * 64 + j / 8 * 8).map_err(|_| invalid())?;
                let y = i32::try_from(b * 256 + i % 4 * 64 + j % 8 * 8).map_err(|_| invalid())?;
                if codec::lookup(out, [x, y, z]) != chunk.first().copied()
                    || codec::lookup(out, [x + 7, y + 7, z]) != chunk.last().copied()
                {
                    return Err(invalid());
                }
            }
        }
    }
    Ok(())
}

/// Scans the installed client `media`, verifies it against the cell
/// catalogue and terrain in `data`, and exclusively creates `output`.
///
/// # Errors
///
/// Rejects a malformed source, unavailable cells, invalid object order,
/// decoder disagreement or any I/O failure. Discard partial writes.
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
    let mut terrain = Vec::new();
    File::open(data.join("terrain.bin"))?
        .take(32 * 1024 * 1024)
        .read_to_end(&mut terrain)?;
    let mut out = MAGIC.to_vec();
    out.resize(4 + CELLS[0] * CELLS[1] * 4, 0);
    let mut totals = [0u64; 16];
    let mut layers = Vec::new();
    let mut walls = Vec::new();
    let mut floors = 0usize;
    let mut clear = 0usize;
    for origin @ [a, b] in cells {
        let header = read(&map.join(format!("{a}_{b}.lotheader")))?;
        let cell = Cell::parse(&header, origin, &tiles)?;
        let raw = read(&map.join(format!("world_{a}_{b}.lotpack")))?;
        let mut planes = vec![[[[0u8; 64]; 64]; 16]; cell.count / 64];
        floors += planes.len();
        cell.scan(&raw, |stack, pos @ [x, y, z]| {
            let (words, []) = stack.as_chunks::<4>() else {
                return Err(invalid());
            };
            layers.clear();
            for w in words {
                let i = usize::try_from(u32::from_le_bytes(*w)).map_err(|_| invalid())?;
                layers.push(*cell.tiles.get(i).ok_or_else(invalid)?);
            }
            let code = classify(&layers)?;
            let square = [
                i32::from(u16::from_be_bytes([a, x])),
                i32::from(u16::from_be_bytes([b, y])),
                i32::from(i8::from_be_bytes([z])),
            ];
            match code {
                WALL_WEST | WALL_NORTH => walls.push((square, code)),
                1 if map_collision::supported(&terrain, square, None) => clear += 1,
                _ => {}
            }
            *at(&mut planes, cell.min, pos).ok_or_else(invalid)? = code;
            Ok(())
        })?;
        for &v in planes.as_flattened().as_flattened().as_flattened() {
            *totals.get_mut(usize::from(v)).ok_or_else(invalid)? += 1;
        }
        pack(&mut out, &cell, &planes)?;
    }
    let mut sides = [0usize; 2];
    let mut levels = std::collections::BTreeMap::new();
    for (pos @ [x, y, z], code) in walls {
        if codec::lookup(&out, pos) != Some(code) {
            return Err(invalid());
        }
        let north = code == WALL_NORTH;
        let other = if north { [x, y - 1, z] } else { [x - 1, y, z] };
        if codec::lookup(&out, other).and_then(codec::count) == Some(1)
            && map_collision::supported(&terrain, other, None)
            && map_collision::supported(&terrain, pos, Some(north))
        {
            *sides.get_mut(usize::from(north)).ok_or_else(invalid)? += 1;
            *levels.entry(z).or_insert(0usize) += 1;
        }
    }
    if sides.contains(&0) {
        return Err(invalid());
    }
    File::create_new(output)?.write_all(&out)?;
    let mut report = io::stdout().lock();
    writeln!(
        report,
        "bytes\t{}\ncell_floors\t{floors}\ncounts_and_candidates\t{totals:?}",
        out.len()
    )?;
    writeln!(
        report,
        "only_floor\t{clear}\nwest_north\t{sides:?}\nwalls_per_level\t{levels:?}"
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/map_structures.rs"]
mod tests;
