//! Offline indoor terrain and table fixture index for the unmodified map.

use super::{Cell, Input, Result, definitions, invalid, mark_complete, read};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};

/// Only the placement properties needed during this pass.
#[derive(Clone, Copy, Default)]
struct Surface {
    /// Plain indoor flooring selected by the movement branch.
    indoor: bool,
    /// Vegetation or alternative surfaces change the modifier.
    excluded: bool,
    /// Table lamp variant in the stock interior lighting sheet.
    lamp: Option<u8>,
    /// Bare Road_07 base variant from the inspected street family.
    road: bool,
    /// Ground overlay variant verified on the edge of that surface.
    shoulder: bool,
}

/// Reads just the name table from one verified `header` for sheet-specific classifications.
///
/// # Errors
///
/// Rejects a missing header, invalid names or excessive counts.
fn surfaces(header: &[u8]) -> Result<Vec<Surface>> {
    let mut r = Input(header);
    r.header(b"LOTH")?;
    let count = r.count(65536)?;
    let mut entries = Vec::new();
    for _ in 0..count {
        let name = r.line()?;
        entries.push(Surface {
            road: name
                .strip_prefix("blends_street_01_")
                .is_some_and(|id| matches!(id, "96" | "101" | "102" | "103")),
            shoulder: name
                .strip_prefix("blends_natural_01_")
                .is_some_and(|id| matches!(id, "24" | "27" | "28" | "31" | "43" | "47")),
            indoor: name.starts_with("floor_carpet_motif_")
                || name.starts_with("floors_interior_carpet_")
                || name.starts_with("floors_interior_tilesandwood_"),
            excluded: name.starts_with("vegetation_")
                || name.starts_with("blends_natural_")
                || name.contains("trees_")
                || name.contains("sand_"),
            lamp: name
                .strip_prefix("lighting_indoor_01_")
                .and_then(|v| v.parse::<u8>().ok())
                .filter(|v| matches!(v,8..=13 |32..=37 |40..=45 |48..=53)),
        });
    }
    Ok(entries)
}

/// Groups sorted floor tiles into horizontal runs of at most 256 positions.
///
/// # Errors
///
/// Rejects duplicate `points` or failure to exclusively create or write `path`.
fn write_rows(path: &Path, mut points: Vec<[u8; 5]>) -> Result<()> {
    points.sort_unstable();
    let mut rows: Vec<[u8; 6]> = Vec::new();
    for [z, a, b, c, d] in points {
        let x = u32::from(u16::from_be_bytes([c, d]));
        if let Some([floor, h, l, u, v, size]) = rows.last_mut()
            && [*floor, *h, *l] == [z, a, b]
        {
            let end = u32::from(u16::from_be_bytes([*u, *v])) + u32::from(*size);
            if x <= end {
                return Err(invalid());
            }
            if x == end + 1 && *size < u8::MAX {
                *size += 1;
                continue;
            }
        }
        rows.push([z, a, b, c, d, 0]);
    }
    File::create_new(path)?.write_all(rows.as_flattened())
}

/// Scans `media` once and creates independent floor and lamp indexes under `out`.
///
/// # Errors
///
/// Rejects malformed or incomplete maps, output under the client installation,
/// existing files and unsuccessful writes. Discard partial outputs on failure.
pub(super) fn run(media: &Path, out: &Path) -> Result<()> {
    let media = media.canonicalize()?;
    let out = out.canonicalize()?;
    let parking = out.join("road-sites.bin");
    let floors = out.join("indoor-runs.bin");
    let lamps = out.join("table-lamps.bin");
    if out.starts_with(media.parent().ok_or_else(invalid)?)
        || floors.try_exists()?
        || lamps.try_exists()?
        || parking.try_exists()?
    {
        return Err(invalid());
    }
    let definitions = definitions(&media)?;
    let map = media.join("maps").join("Muldraugh, KY");
    let rooms = super::map_rooms::interiors(&map)?;
    let mut complete = [[0; 10]; 63];
    let mut sites = Vec::new();
    let mut points = Vec::new();
    let mut lights = Vec::new();
    let mut slots = Vec::new();
    let mut count = 0;
    for entry in fs::read_dir(&map)? {
        let path = entry?.path();
        if path.extension().is_none_or(|v| v != "lotheader") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(invalid)?;
        let (cx, cy) = name.split_once('_').ok_or_else(invalid)?;
        let origin = [
            cx.parse().map_err(|_| invalid())?,
            cy.parse().map_err(|_| invalid())?,
        ];
        mark_complete(&mut complete, origin)?;
        let header = read(&path)?;
        let cell = Cell::parse(&header, origin, &definitions)?;
        let surfaces = surfaces(&header)?;
        let [cx, cy] = origin;
        let mut street = vec![0_u8; 256 * 256];
        cell.scan(
            &read(&map.join(format!("world_{name}.lotpack")))?,
            |layers, position| {
                let [x, y, z] = position;
                let (words, []) = layers.as_chunks::<4>() else {
                    return Err(invalid());
                };
                let index = |word: &[u8; 4]| usize::try_from(u32::from_le_bytes(*word)).ok();
                let Some(first) = words.first().and_then(index) else {
                    return Ok(());
                };
                if !cell
                    .tiles
                    .get(first)
                    .is_some_and(|t| t.floor && !t.skip && !t.special_surface)
                {
                    return Ok(());
                }
                let base = surfaces.get(first).ok_or_else(invalid)?;
                if z == 0 && base.road && words.len() <= 2 && !rooms.contains(&[cx, x, cy, y, z]) {
                    let key = usize::from(u16::from_be_bytes([y, x]));
                    if words.len() == 1 {
                        *street.get_mut(key).ok_or_else(invalid)? = 1;
                    } else if words
                        .last()
                        .and_then(index)
                        .and_then(|i| surfaces.get(i))
                        .is_some_and(|s| s.shoulder)
                    {
                        *street.get_mut(key).ok_or_else(invalid)? = 2;
                    }
                }
                if (!base.indoor && words.len() < 3) || !rooms.contains(&[cx, x, cy, y, z]) {
                    return Ok(());
                }
                if base.indoor
                    && words.iter().all(|w| {
                        index(w)
                            .and_then(|i| surfaces.get(i))
                            .is_some_and(|s| !s.excluded)
                    })
                {
                    if points.len() >= 8_000_000 {
                        return Err(invalid());
                    }
                    points.push([z, cy, y, cx, x]);
                }
                let Some(variant) = words
                    .last()
                    .and_then(index)
                    .and_then(|i| surfaces.get(i)?.lamp)
                else {
                    return Ok(());
                };
                if !words
                    .last()
                    .and_then(index)
                    .and_then(|i| cell.tiles.get(i))
                    .is_some_and(|t| t.switch && !t.skip && !t.decoration)
                    || !words
                        .iter()
                        .rev()
                        .nth(1)
                        .and_then(index)
                        .and_then(|i| cell.tiles.get(i))
                        .is_some_and(|t| t.profile == 2)
                {
                    return Ok(());
                }
                slots.clear();
                cell.square(layers, position, &mut slots)?;
                if let [[_, _, _, _, _, support, 0, 2, _]] = slots.as_slice()
                    && let Some(lamp) = support.checked_add(1).filter(|n| *n <= 127)
                {
                    if lights.len() >= 131_072 {
                        return Err(invalid());
                    }
                    lights.push([cx, x, cy, y, z, lamp, variant]);
                }
                Ok(())
            },
        )?;
        for (row, strip) in street.as_chunks::<256>().0.iter().take(253).enumerate() {
            if !strip.contains(&2) {
                continue;
            }
            for start in 0..=247 {
                let clear = [2, 1, 1, 2].into_iter().enumerate().all(|(delta, kind)| {
                    let at = (row + delta) * 256 + start;
                    street
                        .get(at..at + 9)
                        .is_some_and(|s| s.iter().all(|v| *v == kind))
                });
                if clear {
                    if sites.len() >= 500_000 {
                        return Err(invalid());
                    }
                    sites.push([
                        cx,
                        u8::try_from(start + 4).map_err(|_| invalid())?,
                        cy,
                        u8::try_from(row + 2).map_err(|_| invalid())?,
                    ]);
                }
            }
        }
        count += 1;
    }
    if count != 4065 || points.is_empty() || lights.is_empty() {
        return Err(invalid());
    }
    if sites.is_empty() {
        return Err(invalid());
    }
    sites.sort_unstable();
    File::create_new(parking)?.write_all(sites.as_flattened())?;
    lights.sort_unstable();
    write_rows(&floors, points)?;
    File::create_new(lamps)?.write_all(lights.as_flattened())
}
