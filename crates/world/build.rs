//! Validates spawn defaults and packs offline base-map indexes for the world library.

#[path = "src/geometry/packed.rs"]
mod packed;
#[path = "src/storage/packing.rs"]
mod packing;
#[path = "src/vehicles/parking.rs"]
mod parking;

use packing::{LITERAL, ROW_CODES, STEP_CODES, coordinate, unpack};
use sha2::{Digest, Sha256};
use std::{cmp::Reverse, collections::BTreeMap, env, error::Error, fs, io::Write, path::PathBuf};

/// Appends a fixed-width codebook to `out` and returns the byte assigned to each entry.
///
/// The most frequent `limit` values of `width` bytes in `values` win. Breaking
/// ties by byte sequence makes the output independent of host and build order.
fn table<'a>(
    values: impl Iterator<Item = &'a [u8]>,
    limit: u8,
    width: usize,
    out: &mut Vec<u8>,
) -> BTreeMap<&'a [u8], u8> {
    let mut counts = BTreeMap::new();
    for value in values {
        *counts.entry(value).or_insert(0_usize) += 1;
    }
    let mut ranked: Vec<_> = counts.into_iter().collect();
    ranked.sort_unstable_by_key(|&(value, frequency)| (Reverse(frequency), value));
    let end = out.len() + usize::from(limit) * width;
    let mut codes = BTreeMap::new();
    for (code, (value, _)) in (0..limit).zip(ranked) {
        out.extend_from_slice(value);
        codes.insert(value, code);
    }
    out.resize(end, 0);
    codes
}

/// Specifies which address and attributes to check before compressing an index.
#[derive(Clone, Copy)]
enum Layout {
    /// Storage slots include separate object and container ordinals.
    Storage,
    /// Furniture has a single kind per XYZ coordinate.
    Furniture,
    /// A floor row stores the inclusive horizontal extent after ZYX.
    Run,
    /// A door has one ordinal per leaf at the same XYZ.
    Door,
    /// One double-door or garage panel, indexed by its unique square.
    Panel,
    /// A window occupies one verified ordinal at its XYZ.
    Window,
}

/// Packs `raw` records of width `N` after checking their complete `layout` and address order.
///
/// # Errors
///
/// Rejects empty or incomplete inputs, duplicate or invalid keys, unsupported
/// metadata and any difference after decoding with the production reader.
fn pack<const N: usize>(raw: &[u8], layout: Layout) -> Result<Vec<u8>, Box<dyn Error>> {
    let (records, remainder) = raw.as_chunks::<N>();
    if records.is_empty() || !remainder.is_empty() {
        return Err("invalid map index length".into());
    }
    let mut previous = None;
    let mut last = 0;
    let mut deltas = records.to_vec();
    for (row, encoded) in records.iter().zip(&mut deltas) {
        let (key, tail) = row.split_first_chunk::<5>().ok_or("short map index key")?;
        let [level, _, _, hi, z] = *key;
        let (length, z) = match (layout, tail) {
            (Layout::Storage, [_, 0..=1, 1..=11, 1..=32]) => (7, z),
            (Layout::Furniture, [0..=15]) => (5, z),
            (Layout::Run, [size])
                if u16::from_be_bytes([hi, z])
                    .checked_add(u16::from(*size))
                    .is_some() =>
            {
                (5, level)
            }
            (Layout::Door, [1..=127, flags])
                if matches!(flags & 3, 1 | 2)
                    && (flags & 192 == 0
                        || (flags & 16 == 0 && (flags & 192 == 192 || flags & 44 != 0))) =>
            {
                (6, z)
            }
            (Layout::Panel, [0..=127, flags])
                if matches!(flags >> 4, 1..=14) && (flags >> 4 > 8 || flags & 2 == 0) =>
            {
                (5, z)
            }
            (Layout::Window, [0..=126, flags, metadata])
                if matches!(flags & 3, 1 | 2)
                    && metadata >> 2 <= 6
                    && (matches!(metadata >> 2, 0 | 5) || flags & !3 == 0)
                    && (metadata >> 2 != 5 || flags & 8 != 0)
                    && (flags & 128 == 0 || flags & 64 != 0) =>
            {
                (6, z)
            }
            _ => return Err("invalid map index attributes".into()),
        };
        let address = row.get(..length).ok_or("short map address")?;
        if previous.is_some_and(|p| p >= address) || !(-32..=31).contains(&i8::from_be_bytes([z])) {
            return Err("unsorted, duplicate or invalid map address".into());
        }
        previous = Some(address);
        let next = coordinate(*key);
        let delta = next.checked_sub(last).ok_or("map key regression")?;
        encoded
            .first_chunk_mut::<5>()
            .ok_or("short delta")?
            .copy_from_slice(&delta.to_be_bytes()[3..]);
        last = next;
    }

    let mut out = Vec::new();
    let rows = table(
        deltas.iter().map(|row| row.as_slice()),
        ROW_CODES,
        N,
        &mut out,
    );
    let mut uncommon = Vec::new();
    for row in &deltas {
        if !rows.contains_key(row.as_slice()) {
            uncommon.push(row.split_first_chunk::<5>().ok_or("short map delta")?);
        }
    }
    let steps = table(
        uncommon.iter().map(|(key, _)| key.as_slice()),
        STEP_CODES,
        5,
        &mut out,
    );
    let tails = table(
        uncommon.iter().map(|(_, tail)| *tail),
        LITERAL,
        N - 5,
        &mut out,
    );
    for row in &deltas {
        if let Some(&code) = rows.get(row.as_slice()) {
            out.push(code);
            continue;
        }
        let (key, tail) = row.split_first_chunk::<5>().ok_or("short map delta")?;
        if let Some(&code) = steps.get(key.as_slice()) {
            out.push(ROW_CODES + code);
        } else {
            out.push(LITERAL);
            let mut delta = coordinate(*key);
            while delta >= 128 {
                out.push(u8::try_from(delta & 127)? | 128);
                delta >>= 7;
            }
            out.push(u8::try_from(delta)?);
        }
        if let Some(&code) = tails.get(tail) {
            out.push(code);
        } else {
            out.push(LITERAL);
            out.extend_from_slice(tail);
        }
    }
    if unpack::<N>(&out, records.len()).as_deref() != Some(records) {
        return Err("map index does not round-trip".into());
    }
    Ok(out)
}

/// Checks the built-in region names and coordinates and compiles the ordered defaults.
///
/// Writes the Rust expressions used by the world library under `root`. The
/// default car center is derived from the first region before any run-time override.
///
/// # Errors
///
/// Propagates malformed or duplicate rows, missing parking and output failures.
fn defaults(root: &std::path::Path) -> Result<(), Box<dyn Error>> {
    let source = fs::read_to_string("data/spawns.tsv")?;
    let mut regions = Vec::new();
    for line in source.lines() {
        let mut fields = line.split('\t');
        let (Some(name), Some(x), Some(y), Some(z), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err("invalid spawn columns".into());
        };
        let z = z.parse::<i8>()?;
        if name.trim().is_empty()
            || regions.iter().any(|(old, _)| *old == name)
            || !(-32..=31).contains(&z)
        {
            return Err("invalid spawn region or level".into());
        }
        regions.push((
            name,
            [
                i32::from(x.parse::<u16>()?),
                i32::from(y.parse::<u16>()?),
                i32::from(z),
            ],
        ));
    }
    let (_, tile) = regions.first().ok_or("missing default spawn")?;
    let center = parking::parking_near(*tile).ok_or("default spawn without road space")?;
    fs::write(root.join("initial_parking.rs"), format!("{center:?}"))?;
    fs::write(root.join("regions.rs"), format!("{regions:?}"))?;
    Ok(())
}

/// Compresses the scanner output for `layout` and writes it under `root`.
///
/// The build host alone links the encoder. Check every byte using the same
/// bounded reader that will open the embedded streams on the target.
/// Bind the disk cache to the original bytes independently of XZ settings.
///
/// # Errors
///
/// Propagates file and codec errors and rejects any round-trip difference.
fn compress_map(root: &std::path::Path, layout: packed::Layout) -> Result<(), Box<dyn Error>> {
    let name = layout.name;
    let raw = fs::read(format!("data/{name}.bin"))?;
    let options = lzma_rust2::XzOptions::with_preset(6);
    let mut encoder = lzma_rust2::XzWriter::new(Vec::new(), options)?;
    encoder.write_all(&raw)?;
    let stream = encoder.finish()?;
    let restored = layout
        .decode(&stream)
        .map_err(|e| format!("invalid {name} index: {e}"))?;
    if *restored != *raw {
        return Err(format!("{name} index failed the LZMA2 round trip").into());
    }
    fs::write(root.join(format!("{name}.xz")), stream)?;
    fs::write(root.join(format!("{name}.sha256")), Sha256::digest(&raw))?;
    Ok(())
}

/// Validates the address counts against the interaction masks before publishing.
///
/// # Errors
///
/// Propagates Cargo environment, output, input and round-trip failures.
fn main() -> Result<(), Box<dyn Error>> {
    let mut cargo = std::io::stdout().lock();
    for path in [
        "build.rs",
        "src/geometry/packed.rs",
        "src/storage/packing.rs",
        "src/vehicles/parking.rs",
        "data/spawns.tsv",
        "data/road-sites.bin",
        "data/storage.bin",
        "data/unstocked.bin",
        "data/racks.bin",
        "data/cartons.bin",
        "data/reach.bin",
        "data/indoor-runs.bin",
        "data/map-doors.bin",
        "data/door-panels.bin",
        "data/window-floors.bin",
    ] {
        writeln!(cargo, "cargo::rerun-if-changed={path}")?;
    }
    let root = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing Cargo output directory")?);
    for layout in [packed::TERRAIN, packed::STRUCTURES] {
        writeln!(cargo, "cargo::rerun-if-changed=data/{}.bin", layout.name)?;
        compress_map(&root, layout)?;
    }
    defaults(&root)?;
    let slots = fs::read("data/storage.bin")?;
    let sites = fs::read("data/cartons.bin")?;
    let counts = [slots.len() / 9, sites.len() / 6];
    let policy = fs::read("data/unstocked.bin")?;
    if policy.len() != counts[0].div_ceil(8) {
        return Err("invalid storage loot mask length".into());
    }
    let rows = slots.as_chunks::<9>().0;
    let racks = fs::read("data/racks.bin")?;
    let (rack_rows, tail) = racks.as_chunks::<3>();
    if !tail.is_empty() || rack_rows.windows(2).any(|p| matches!(p,[a,b] if a >= b)) {
        return Err("invalid rack index ordering".into());
    }
    for &[a, b, c] in rack_rows {
        let i = usize::try_from(u32::from_be_bytes([0, a, b, c]))?;
        let row = rows.get(i).ok_or("rack outside storage index")?;
        let disabled = policy.get(i / 8).ok_or("rack outside policy index")? & (1 << (i % 8)) != 0;
        if !matches!(
            (row, disabled),
            ([.., 0, 5, _], false) | ([.., 0, 6, _], true)
        ) {
            return Err("invalid clothing rack slot".into());
        }
    }
    for (i, &byte) in policy.iter().enumerate() {
        for bit in 0..8 {
            if byte & (1 << bit) != 0
                && !matches!(
                    rows.get(i * 8 + bit),
                    Some([.., 0, 6, _] | [.., 0..=1, 10, _])
                )
            {
                return Err("invalid unstocked storage or refrigerated address".into());
            }
        }
    }
    if u64::try_from(counts.iter().sum::<usize>())? != fs::metadata("data/reach.bin")?.len() {
        return Err("map indices and reach masks disagree".into());
    }
    let runs = fs::read("data/indoor-runs.bin")?;
    let doors = fs::read("data/map-doors.bin")?;
    let panels = fs::read("data/door-panels.bin")?;
    let windows = fs::read("data/window-floors.bin")?;
    let counts = [
        counts[0],
        counts[1],
        runs.len() / 6,
        doors.len() / 7,
        windows.len() / 8,
        panels.len() / 7,
    ];
    let storage = pack::<9>(&slots, Layout::Storage)?;
    let furniture = pack::<6>(&sites, Layout::Furniture)?;
    fs::write(root.join("indoor.pack"), pack::<6>(&runs, Layout::Run)?)?;
    fs::write(root.join("doors.pack"), pack::<7>(&doors, Layout::Door)?)?;
    fs::write(root.join("panels.pack"), pack::<7>(&panels, Layout::Panel)?)?;
    fs::write(
        root.join("windows.pack"),
        pack::<8>(&windows, Layout::Window)?,
    )?;
    fs::write(root.join("storage.pack"), storage)?;
    fs::write(root.join("cartons.pack"), furniture)?;
    fs::write(root.join("map_counts.rs"), format!("{counts:?}"))?;
    Ok(())
}
