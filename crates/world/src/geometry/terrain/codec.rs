//! Shared, bounded reader for the offline collision masks.
//!
//! The developer scanner validates every emitted chunk through this reader.

/// The surviving objects support a floor, including a stair step.
pub(super) const FLOOR: u32 = 1 << 0;
/// An immovable solid blocks ordinary entry.
pub(super) const SOLID: u32 = 1 << 1;
/// A transparent solid remains after checking floors over water.
pub(super) const SOLID_TRANS: u32 = 1 << 2;
/// Exposed water with no usable floor above it.
pub(super) const WATER: u32 = 1 << 3;
/// A tree survives placement, independently of solidity.
pub(super) const TREE: u32 = 1 << 4;
/// A fixed collider closes the west edge.
pub(super) const WEST: u32 = 1 << 5;
/// A fixed collider closes the north edge.
pub(super) const NORTH: u32 = 1 << 6;
/// A southeast corner post is present.
pub(super) const SOUTHEAST: u32 = 1 << 7;
/// A placed door leaf occupies the west axis before any changes.
pub(super) const DOOR_WEST: u32 = 1 << 8;
/// A placed door leaf occupies the north axis before any changes.
pub(super) const DOOR_NORTH: u32 = 1 << 9;
/// A west-facing window frame or pane occupies this edge.
pub(super) const WINDOW_WEST: u32 = 1 << 10;
/// A north-facing window frame or pane occupies this edge.
pub(super) const WINDOW_NORTH: u32 = 1 << 11;
/// A climbable obstacle crosses the west edge.
pub(super) const HOPPABLE_WEST: u32 = 1 << 12;
/// A climbable obstacle crosses the north edge.
pub(super) const HOPPABLE_NORTH: u32 = 1 << 13;
/// A mutable furniture origin or landing requires an occupancy lookup.
pub(super) const MOVABLE: u32 = 1 << 14;
/// The room qualifies for the client's garage storage adjustment.
pub(super) const VEHICLE_GARAGE: u32 = 1 << 15;
/// A west cut participates in the object reach check.
pub(super) const CUT_WEST: u32 = 1 << 16;
/// A north cut participates in the object reach check.
pub(super) const CUT_NORTH: u32 = 1 << 17;
/// Bit shift for three bits of stair information. Seven means unresolved.
pub(super) const STAIRS: u32 = 18;
/// Verified rectangular bounds in units of 256 tiles.
pub(super) const CELLS: [usize; 2] = [78, 63];
/// First four bytes of the map directory.
pub(super) const FORMAT: &[u8; 4] = b"RZT2";
/// Address of the 256 shared terrain words following the cell pointer array.
pub(super) const TABLE: usize = 4 + CELLS[0] * CELLS[1] * 4;
/// Number of bytes reserved for deterministic three-byte palette entries.
pub(super) const TABLE_BYTES: usize = 256 * 3;
/// Uniform chunk and strip codes, in ascending order.
pub(super) const COMMON: [u32; 5] = [
    0,
    FLOOR,
    FLOOR | TREE | SOLID,
    FLOOR | TREE,
    FLOOR | WATER | SOLID_TRANS,
];

/// Pascal coefficients for subsets of up to 19 positions of one chunk.
///
/// The largest entry fits in 56 bits. The extra row for 64 supplies
/// the first out-of-range rank for each population.
pub(super) const COMBINATIONS: [[u64; 20]; 65] = {
    let mut table = [[0u64; 20]; 65];
    let mut n = 0;
    while n <= 64 {
        table[n][0] = 1;
        if n > 0 {
            let mut k = 1;
            while k < 20 {
                table[n][k] = table[n - 1][k - 1] + table[n - 1][k];
                k += 1;
            }
        }
        n += 1;
    }
    table
};

/// Number of bytes occupied by a subset with the given population.
///
/// Population 20 denotes a complete, literal 64-bit mask.
const SIZES: [usize; 21] = {
    let mut sizes = [0; 21];
    let mut k = 1;
    while k < 20 {
        let mut top = COMBINATIONS[64][k] - 1;
        while top != 0 {
            sizes[k] += 1;
            top >>= 8;
        }
        k += 1;
    }
    sizes[20] = 8;
    sizes
};

/// Returns the number of bytes occupied by a valid subset `count`.
pub(crate) fn subset_size(count: u8) -> Option<usize> {
    SIZES.get(usize::from(count)).copied()
}

/// Returns the exact number of payload bytes selected by `code`.
pub(super) fn size(code: u8) -> usize {
    match code {
        0..=4 => 0,
        5..=63 => SIZES[usize::from((code - 5) % 20 + 1)],
        64..=255 => usize::from(code - 63),
    }
}

/// Tests membership of `slot` in a `count`-element subset ranked in `body`.
///
/// Higher positions partition the ordered subsets into those that
/// omit and those that include the current position. Only bits down
/// to the requested position are visited.
pub(crate) fn contains(body: &[u8], count: u8, slot: u8) -> Option<bool> {
    if slot >= 64 {
        return None;
    }
    if body.len() != subset_size(count)? {
        return None;
    }
    let mut bytes = [0u8; 8];
    bytes.get_mut(..body.len())?.copy_from_slice(body);
    let mut rank = u64::from_le_bytes(bytes);
    if count == 20 {
        return Some(rank & (1u64 << slot) != 0);
    }
    let mut remaining = usize::from(count);
    if rank >= *COMBINATIONS[64].get(remaining)? {
        return None;
    }
    for pos in (usize::from(slot)..64).rev() {
        let omitted = *COMBINATIONS.get(pos)?.get(remaining)?;
        if rank >= omitted {
            if pos == usize::from(slot) {
                return Some(true);
            }
            if remaining <= 1 {
                return Some(false);
            }
            rank -= omitted;
            remaining -= 1;
        }
    }
    Some(false)
}

/// Reads a little-endian 24-bit terrain word at `offset` in `data`.
fn mask(data: &[u8], offset: usize) -> Option<u32> {
    let &[a, b, c] = data.get(offset..)?.first_chunk()?;
    Some(u32::from_le_bytes([a, b, c, 0]))
}

/// Resolves `slot` from shared `table`, a chunk `code` and its exact `body`.
///
/// Returns nothing for invalid lengths, unsupported codes or palette indices.
pub(super) fn chunk(table: &[u8], code: u8, body: &[u8], slot: u8) -> Option<u32> {
    if slot >= 64 || body.len() != size(code) {
        return None;
    }
    match code {
        0..=4 => COMMON.get(usize::from(code)).copied(),
        5..=63 => {
            let family = (code - 5) / 20;
            let hit = contains(body, (code - 5) % 20 + 1, slot)?;
            let id = if hit == (family != 2) {
                2 + usize::from(family == 1)
            } else {
                1
            };
            COMMON.get(id).copied()
        }
        255 => mask(body, usize::from(slot) * 3),
        _ => {
            let (&tag, values) = body.split_first()?;
            if tag == 0 {
                let (&counts, masks) = values.split_first()?;
                let population = |v: u8| if v == 15 { 20 } else { v + 1 };
                let (hard, soft) = (population(counts >> 4), population(counts & 15));
                let (a, b) = masks.split_at_checked(subset_size(hard)?)?;
                if contains(a, hard, slot)? {
                    return Some(COMMON[2]);
                }
                return Some(if contains(b, soft, slot)? {
                    COMMON[3]
                } else {
                    FLOOR
                });
            }
            let label = tag & !64;
            let stride = if tag & 64 != 0 { 1 } else { 3 };
            let word = |offset| {
                if stride == 1 {
                    mask(table, usize::from(*values.get(offset)?) * 3)
                } else {
                    mask(values, offset)
                }
            };
            if label & 128 != 0 {
                let width = stride + 1;
                if !values.len().is_multiple_of(width) {
                    return None;
                }
                for i in (0..values.len()).step_by(width) {
                    if *values.get(i)? == slot {
                        return word(i + 1);
                    }
                }
                return COMMON.get(usize::from(label & 127)).copied();
            }
            if !(1..=32).contains(&label) {
                return None;
            }
            if label == 1 {
                return word(0);
            }
            let count = usize::from(label);
            let width = usize::try_from((label - 1).checked_ilog2().map_or(0, |n| n + 1)).ok()?;
            let packed = values.get(count * stride..)?;
            let offset = usize::from(slot) * width;
            let pair = u16::from_le_bytes([
                *packed.get(offset / 8)?,
                packed.get(offset / 8 + 1).copied().unwrap_or(0),
            ]);
            let id = usize::from((pair >> (offset % 8)) & ((1 << width) - 1));
            if id >= count {
                return None;
            }
            word(id * stride)
        }
    }
}

/// Reads an absolute byte offset or a strip code from `bytes` at `slot`.
fn offset(bytes: &[u8], slot: usize) -> Option<usize> {
    let raw = *bytes.get(slot.checked_mul(4)?..)?.first_chunk()?;
    usize::try_from(u32::from_le_bytes(raw)).ok()
}

/// Resolves a cell offset, signed floor, strip and chunk for `square`.
///
/// Returns nothing for a missing cell, level, malformed address or payload.
pub(super) fn lookup(bytes: &[u8], [x, y, z]: [i32; 3]) -> Option<u32> {
    let (version, root) = bytes.split_first_chunk::<4>()?;
    let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
    let [width, height] = CELLS;
    if version != FORMAT || x / 256 >= width || y / 256 >= height || !(-32..=31).contains(&z) {
        return None;
    }
    let cell = offset(root, (x / 256) * height + y / 256)?;
    if cell == 0 {
        return None;
    }
    let (&[min, levels], directory) = bytes.get(cell..)?.split_first_chunk::<2>()?;
    let level = usize::try_from(z - i32::from(i8::from_be_bytes([min]))).ok()?;
    if level >= usize::from(levels) {
        return None;
    }
    let plane = offset(directory, level)?;
    let strip = offset(bytes.get(plane..)?, (x / 8) % 32)?;
    if let Some(&uniform) = COMMON.get(strip) {
        return Some(uniform);
    }
    let (codes, payload) = bytes.get(strip..)?.split_first_chunk::<32>()?;
    let column = (y / 8) % 32;
    let code = *codes.get(column)?;
    let start: usize = codes.get(..column)?.iter().map(|&c| size(c)).sum();
    let body = payload.get(start..start + size(code))?;
    let slot = u8::try_from(x % 8 * 8 + y % 8).ok()?;
    chunk(bytes.get(TABLE..TABLE + TABLE_BYTES)?, code, body, slot)
}
