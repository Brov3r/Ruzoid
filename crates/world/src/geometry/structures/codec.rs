//! Bounded random access to static object counts and wall candidates.
//!
//! The scanner and the world use the same chunk decoder. All positions
//! are X-major, including the 64 slots within a chunk.

use super::{contains, subset_size};

/// Structure directory version.
pub(super) const MAGIC: &[u8; 4] = b"RZS1";
/// Bounding source cell dimensions before sparse coverage checks.
pub(super) const CELLS: [usize; 2] = [78, 63];
/// Original floor followed by a plain west-facing wall.
pub(super) const WALL_WEST: u8 = 11;
/// Original floor followed by a plain north-facing wall.
pub(super) const WALL_NORTH: u8 = 12;

/// Returns the initial count for a decoded square `code`.
pub(super) fn count(code: u8) -> Option<u8> {
    match code {
        0..=10 => Some(code),
        WALL_WEST | WALL_NORTH => Some(2),
        _ => None,
    }
}

/// Returns the payload size in bytes for one chunk `code`.
fn size(code: u8) -> Option<usize> {
    match code {
        0..=2 => Some(0),
        3..=122 => subset_size((code - 3) % 20 + 1),
        123..=212 => Some((usize::from((code - 123) % 30 + 1) * 10).div_ceil(8)),
        213..=228 => Some(16 + usize::from(code - 213)),
        229 => Some(32),
        _ => None,
    }
}

/// Reads the nibble at `index`, low half first, in `packed`.
fn nibble(packed: &[u8], index: usize) -> Option<u8> {
    Some((packed.get(index / 2)? >> ((index % 2) * 4)) & 15)
}

/// Decodes a single position `slot` from the exact `body` of chunk `code`.
pub(super) fn chunk(code: u8, body: &[u8], slot: u8) -> Option<u8> {
    if slot >= 64 || size(code)? != body.len() {
        return None;
    }
    match code {
        0..=2 => Some(code),
        3..=122 => {
            let mode = code - 3;
            let (lo, hi) = match mode / 40 {
                0 => (0, 1),
                1 => (0, 2),
                _ => (1, 2),
            };
            let high = contains(body, mode % 20 + 1, slot)? ^ (mode % 40 >= 20);
            Some(if high { hi } else { lo })
        }
        123..=212 => {
            let mode = code - 123;
            for k in 0..=usize::from(mode % 30) {
                let bit = k * 10;
                let pair = u16::from_le_bytes(*body.get(bit / 8..)?.first_chunk()?) >> (bit % 8);
                match (pair & 63).cmp(&u16::from(slot)) {
                    std::cmp::Ordering::Less => continue,
                    std::cmp::Ordering::Equal => return u8::try_from((pair >> 6) & 15).ok(),
                    std::cmp::Ordering::Greater => break,
                }
            }
            Some(mode / 30)
        }
        213..=228 => {
            let lo = u64::from_le_bytes(*body.first_chunk()?);
            let hi = u64::from_le_bytes(*body.get(8..)?.first_chunk()?);
            let bit = 1u64 << slot;
            if lo & hi & bit == 0 {
                Some(u8::from(lo & bit != 0) + 2 * u8::from(hi & bit != 0))
            } else {
                let rank = usize::try_from((lo & hi & (bit - 1)).count_ones()).ok()?;
                nibble(body.get(16..)?, rank)
            }
        }
        229 => nibble(body, usize::from(slot)),
        _ => None,
    }
}

/// Returns the little-endian pointer at `index` in a 32-bit `directory`.
fn address(directory: &[u8], index: usize) -> Option<usize> {
    let at = index.checked_mul(4)?;
    usize::try_from(u32::from_le_bytes(*directory.get(at..)?.first_chunk()?)).ok()
}

/// Selects a `slot` within chunk `id` of a mixed group starting at `data`.
fn group(data: &[u8], id: usize, slot: u8) -> Option<u8> {
    let (&default, rest) = data.split_first()?;
    let (codes, bodies, index) = if default == 255 {
        let (codes, bodies) = rest.split_at_checked(64)?;
        (codes, bodies, id)
    } else {
        if default > 2 || id >= 64 {
            return None;
        }
        let mask = u64::from_le_bytes(*rest.first_chunk()?);
        let bit = 1u64 << id;
        if mask & bit == 0 {
            return Some(default);
        }
        let n = usize::try_from(mask.count_ones()).ok()?;
        let (codes, bodies) = rest.get(8..)?.split_at_checked(n)?;
        let index = usize::try_from((mask & (bit - 1)).count_ones()).ok()?;
        (codes, bodies, index)
    };
    let code = *codes.get(index)?;
    let mut at = 0;
    for &prev in codes.get(..index)? {
        at += size(prev)?;
    }
    chunk(code, bodies.get(at..at + size(code)?)?, slot)
}

/// Reads the initial placement code at world coordinates `square` in `data`.
///
/// Returns nothing for missing source planes, malformed directories or
/// a position outside the base map. Unknown placement is a separate code.
pub(super) fn lookup(data: &[u8], [x, y, z]: [i32; 3]) -> Option<u8> {
    if data.first_chunk()? != MAGIC {
        return None;
    }
    let x = usize::try_from(x).ok()?;
    let y = usize::try_from(y).ok()?;
    let z = i8::try_from(z).ok()?;
    if x / 256 >= CELLS[0] || y / 256 >= CELLS[1] {
        return None;
    }
    let start = address(data.get(4..)?, x / 256 * CELLS[1] + y / 256)?;
    if start < 4 + CELLS[0] * CELLS[1] * 4 {
        return None;
    }
    let cell = data.get(start..)?;
    let &[min, levels] = cell.first_chunk()?;
    let level = usize::try_from(i16::from(z) - i16::from(i8::from_be_bytes([min]))).ok()?;
    if level >= usize::from(levels) {
        return None;
    }
    let plane = data.get(address(cell.get(2..)?, level)?..)?;
    let which = x / 64 % 4 * 4 + y / 64 % 4;
    let offset = u16::from_le_bytes(*plane.get(which * 2..)?.first_chunk()?);
    if offset < 3 {
        return u8::try_from(offset).ok();
    }
    if offset < 32 {
        return None;
    }
    let id = x / 8 % 8 * 8 + y / 8 % 8;
    let slot = u8::try_from(x % 8 * 8 + y % 8).ok()?;
    group(plane.get(usize::from(offset)..)?, id, slot)
}
