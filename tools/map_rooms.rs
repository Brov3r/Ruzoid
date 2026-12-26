//! Resolves static interiors across lot-header boundaries.

use super::{Input, invalid, map_audit::origins, read};
use std::{collections::HashSet, io::Result, path::Path};

/// Big-endian X and Y in tiles and a signed elevation byte.
type Address = [u8; 5];

/// Projects the room section of `header` at source-cell coordinates `origin`.
///
/// The caller's `rooms` can contain overlapping rectangles from other headers.
/// `budget` bounds all rectangle work, including overlapping area.
///
/// # Errors
///
/// Rejects a malformed header, excessive area or coordinates outside the map.
fn extend(
    header: &[u8],
    origin: [u8; 2],
    rooms: &mut HashSet<Address>,
    budget: &mut usize,
) -> Result<()> {
    let mut src = Input(header);
    src.header(b"LOTH")?;
    for _ in 0..src.count(65536)? {
        src.line()?;
    }
    if src.int()? != 8 || src.int()? != 8 {
        return Err(invalid());
    }
    src.take(8)?;
    let [base_x, base_y] = origin.map(|p| i32::from(p) * 256);
    for _ in 0..src.count(65536)? {
        let outside = src.line()?.eq_ignore_ascii_case("emptyoutside");
        let z = i8::try_from(src.int()?)
            .map_err(|_| invalid())?
            .to_be_bytes()[0];
        for _ in 0..src.count(65536)? {
            let x = base_x.checked_add(src.int()?).ok_or_else(invalid)?;
            let y = base_y.checked_add(src.int()?).ok_or_else(invalid)?;
            let w = src.count(78 * 256)?;
            let h = src.count(63 * 256)?;
            *budget = budget.checked_sub(w * h).ok_or_else(invalid)?;
            let x = usize::try_from(x).map_err(|_| invalid())?;
            let y = usize::try_from(y).map_err(|_| invalid())?;
            if x + w > 78 * 256 || y + h > 63 * 256 {
                return Err(invalid());
            }
            if outside {
                continue;
            }
            for dx in x..x + w {
                let [a, u] = u16::try_from(dx).map_err(|_| invalid())?.to_be_bytes();
                for dy in y..y + h {
                    let [b, v] = u16::try_from(dy).map_err(|_| invalid())?.to_be_bytes();
                    rooms.insert([a, u, b, v, z]);
                }
            }
        }
        let count = src.count(65536)?;
        src.take(count * 12)?;
    }
    Ok(())
}

/// Returns full interior coordinates for every header in the base `map` directory.
///
/// Rectangles are not clipped to their source cells. The empty-outside
/// designation does not provide room membership on any floor.
///
/// # Errors
///
/// Rejects incomplete maps, malformed headers or excessive rectangle area.
pub(super) fn interiors(map: &Path) -> Result<HashSet<Address>> {
    let mut rooms = HashSet::new();
    let mut budget = 16_777_216;
    for origin @ [a, b] in origins(map, None)? {
        let header = read(&map.join(format!("{a}_{b}.lotheader")))?;
        extend(&header, origin, &mut rooms, &mut budget)?;
    }
    Ok(rooms)
}

#[cfg(test)]
#[path = "tests/map_rooms.rs"]
mod tests;
