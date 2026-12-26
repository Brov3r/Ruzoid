//! Invariants of the generated protocol address set.

use super::*;

/// Checks storage eligibility against the sorted map and compartment contract.
///
/// # Panics
///
/// Fails if a new slot shadows a freezer, inherits a room-specific loot
/// profile, disables an existing address or points to a different object.
#[test]
fn primary_storage_policy() {
    let mut totals = [0_usize; 2];
    let mut unstocked = [0_usize; 3];
    let mut first = 0;
    for &[a, b, c, d, z, object, index, _, _] in &catalog().unwrap().rows {
        let square = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let (slot, eligible) = lookup_with_policy(square, object.into(), index.into()).unwrap();
        totals[usize::from(eligible)] += 1;
        if !eligible {
            match (index, slot.profile) {
                (0, Profile::Storage) => unstocked[0] += 1,
                (0, Profile::Fridge) => unstocked[1] += 1,
                (1, Profile::Fridge) => {
                    let primary = lookup_with_policy(square, object.into(), 0).unwrap();
                    assert!(!primary.1);
                    unstocked[2] += 1;
                }
                _ => panic!("unsupported empty compartment"),
            }
            if object == 0 {
                assert_eq!((index, square[2]), (0, 1));
                first += 1;
            }
        }
    }
    assert_eq!(totals, [64_670, 220_259]);
    assert_eq!(unstocked, [64_280, 220, 170]);
    assert_eq!(first, 11);
    assert_eq!(
        lookup_with_policy([10609, 9953, 1], 2, 0),
        Some((
            Slot {
                profile: Profile::Storage,
                capacity: 10
            },
            false
        ))
    );
    assert!(lookup_with_policy([10609, 9953, 1], 2, 1).is_none());
    assert!(lookup_with_policy([10609, 9953, 1], -1, 0).is_none());
    assert!(lookup_with_policy([10605, 9964, 1], 1, 0).unwrap().1);
}

/// Physical clothing racks and shop counters can share a loot policy.
///
/// # Panics
///
/// Fails if a room hint creates a rack, a new empty rack is missed or
/// another slot of the same object inherits that physical restriction.
#[test]
fn clothing_rack_uses_the_physical_parent() {
    let active = [10628, 9911, 0];
    let shop = [10636, 9906, 0];
    let empty = [10604, 10382, 0];
    for (square, object) in [(active, 2), (shop, 1)] {
        assert_eq!(
            lookup(square, object, 0).unwrap().profile,
            Profile::ClothingStore
        );
    }
    assert!(clothing_rack(active, 2, 0));
    assert!(!clothing_rack(shop, 1, 0));
    assert!(!lookup_with_policy(empty, 2, 0).unwrap().1);
    assert!(clothing_rack(empty, 2, 0));
    assert!(!clothing_rack(empty, 2, 1));
    assert!(!clothing_rack(empty, 1, 0));
    let mut totals = [0; 2];
    for &[a, b, c] in RACKS {
        let i = usize::try_from(u32::from_be_bytes([0, a, b, c])).unwrap();
        let [a, b, c, d, z, object, slot, _, _] = catalog().unwrap().rows[i];
        let square = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        assert!(clothing_rack(square, object.into(), slot.into()));
        totals[usize::from(
            lookup_with_policy(square, object.into(), slot.into())
                .unwrap()
                .1,
        )] += 1;
    }
    assert_eq!(totals, [64, 3625]);
}

/// Confirms every passive declaration is separate from all disclosed inventories.
///
/// # Panics
///
/// Fails on duplicate keys, a misdirected link or a missing original declaration.
#[test]
fn trough_ownership_is_passive() {
    let (rows, tail) = include_bytes!("../../data/troughs.bin").as_chunks::<8>();
    assert!(tail.is_empty());
    assert!(rows.windows(2).all(|pair| pair[0][..6] < pair[1][..6]));
    let mut totals = [0; 4];
    for &[a, b, c, d, z, index, dx, dy] in rows {
        let x = i32::from(u16::from_be_bytes([a, b]));
        let y = i32::from(u16::from_be_bytes([c, d]));
        let z = i32::from(i8::from_be_bytes([z]));
        let object = i16::from(index);
        for slot in [0, 1] {
            assert!(lookup([x, y, z], object, slot).is_none());
        }
        match trough([x, y, z], object).unwrap() {
            Trough::Owner => {
                assert_eq!([dx, dy], [0; 2]);
                totals[0] += 1;
            }
            Trough::Linked { square, object } => {
                assert_eq!(square, [x + i32::from(dx), y + i32::from(dy), z]);
                assert_ne!(square, [x, y, z]);
                assert_eq!(trough(square, object), Some(Trough::Owner));
                totals[1] += 1;
            }
            Trough::Untyped => {
                assert_eq!([dx, dy], [254; 2]);
                totals[2] += 1;
            }
            Trough::Unresolved => {
                assert_eq!([dx, dy], [255; 2]);
                totals[3] += 1;
            }
        }
    }
    assert_eq!(totals, [2223, 231, 416, 4]);
    assert_eq!(count() + rows.len(), 287_803);
    for index in [-1, 0, 2, 257] {
        assert_eq!(trough([32, 9439, 0], index), None);
    }
    assert_eq!(trough([32, 9439, 1], 1), None);
}

/// Two neighboring compartments on a newly resolved appliance square stay distinct.
///
/// # Panics
///
/// Fails if the underlying counter and its appliance share a slot,
/// acquire a generated inventory or authorize an unrelated ordinal.
#[test]
fn extended_storage_neighbors() {
    let square = [10609, 9964, 0];
    for (object, capacity) in [(2, 16), (3, 5)] {
        let (slot, eligible) = lookup_with_policy(square, object, 0).unwrap();
        assert_eq!((slot.profile, slot.capacity), (Profile::Storage, capacity));
        assert!(!eligible);
        assert!(lookup_with_policy(square, object, 1).is_none());
    }
    assert!(lookup_with_policy(square, 1, 0).is_none());
    assert!(lookup_with_policy(square, 4, 0).is_none());
}

/// Checks framing, ordering, unique keys, supported policies and index bounds.
///
/// # Panics
///
/// Fails on an empty, ambiguous, malformed or inaccessible catalog.
#[test]
fn address_catalog() {
    prepare().unwrap();
    let rows = &catalog().unwrap().rows;
    assert_eq!(
        rows.as_flattened(),
        include_bytes!("../../data/storage.bin")
    );
    assert_eq!(include_bytes!("../../data/storage.bin").len(), count() * 9);
    assert!(!rows.is_empty());
    assert!(rows.windows(2).all(|pair| pair[0][..7] < pair[1][..7]));
    for &[a, b, c, d, z, object, index, profile, capacity] in rows {
        let tile = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let slot = lookup(tile, i16::from(object), i16::from(index)).unwrap();
        assert_eq!(slot.profile, Profile::try_from(profile).unwrap());
        assert_eq!(slot.capacity, capacity);
        assert!(occupied(tile));
    }
    for coordinate in [-1, 65536] {
        assert!(!occupied([coordinate, 0, 0]));
        assert!(lookup([0, coordinate, 0], 0, 0).is_none());
    }
}

/// Checks literal fallbacks for future map updates and rejects malformed streams.
///
/// # Panics
///
/// Fails if a literal tail, 40-bit address or record boundary changes.
#[test]
fn packed_boundaries() {
    use packing::{LITERAL, ROW_CODES, STEP_CODES, unpack};
    let mut stream =
        vec![
            0;
            usize::from(ROW_CODES) * 9 + usize::from(STEP_CODES) * 5 + usize::from(LITERAL) * 4
        ];
    let header = stream.len();
    stream.extend([LITERAL, 255, 255, 255, 255, 255, 31, LITERAL, 1, 0, 9, 20]);
    assert_eq!(
        unpack::<9>(&stream, 1).unwrap().as_ref(),
        &[[255, 255, 255, 255, 255, 1, 0, 9, 20]]
    );
    for n in [
        0,
        header - 1,
        header,
        header + 2,
        header + 7,
        stream.len() - 1,
    ] {
        assert!(unpack::<9>(&stream[..n], 1).is_none());
    }
    assert!(unpack::<9>(&stream, 0).is_none());
    assert!(unpack::<9>(&stream, 2).is_none());
    stream.push(0);
    assert!(unpack::<9>(&stream, 1).is_none());
    stream[header + 6] = 32;
    assert!(unpack::<9>(&stream, 2).is_none());
    stream[header + 6] = 128;
    assert!(unpack::<9>(&stream, 2).is_none());
}

/// Checks that repeated startup shares the arrays and bounds the embedded footprint.
///
/// # Panics
///
/// Fails if either stream grows to half its input size or a reload replaces the arrays.
#[test]
fn shared_index() {
    prepare().unwrap();
    let before = catalog().unwrap();
    prepare().unwrap();
    let after = catalog().unwrap();
    assert!(std::ptr::eq(before.rows.as_ref(), after.rows.as_ref()));
    assert!(std::ptr::eq(before.sites.as_ref(), after.sites.as_ref()));
    let slots = include_bytes!(concat!(env!("OUT_DIR"), "/storage.pack"));
    let sites = include_bytes!(concat!(env!("OUT_DIR"), "/cartons.pack"));
    assert!(slots.len() * 2 < before.rows.len() * 9);
    assert!(sites.len() * 2 < before.sites.len() * 6);
}

/// Measures startup separately from full sweeps of the original and restored rows.
///
/// Run this test alone in release mode so the process starts with a cold catalog.
///
/// # Errors
///
/// Propagates index preparation and measurement output failures.
///
/// # Panics
///
/// Fails if any measured key is missing or resolves to the wrong original row.
#[test]
#[ignore = "manual release timing, see tools/map-discovery.md"]
fn index_cost() -> io::Result<()> {
    use std::{hint::black_box, io::Write, time::Instant};

    let start = Instant::now();
    prepare()?;
    let setup = start.elapsed();
    let original = include_bytes!("../../data/storage.bin").as_chunks::<9>().0;
    let sweep = |source: fn() -> &'static [[u8; 9]]| {
        let start = Instant::now();
        for (i, row) in original.iter().enumerate() {
            let key = black_box(&row[..7]);
            assert_eq!(source().binary_search_by(|r| r[..7].cmp(key)), Ok(i));
        }
        start.elapsed().as_micros()
    };
    let mut raw = [0; 7];
    let mut packed = [0; 7];
    for (a, b) in raw.iter_mut().zip(&mut packed) {
        *a = sweep(|| include_bytes!("../../data/storage.bin").as_chunks::<9>().0);
        *b = sweep(|| &catalog().unwrap().rows);
    }
    raw.sort_unstable();
    packed.sort_unstable();
    writeln!(
        io::stdout().lock(),
        "prepare_us={} storage_rows={} original_median_us={} restored_median_us={}",
        setup.as_micros(),
        original.len(),
        raw[3],
        packed[3]
    )
}

/// Checks all compressed building indexes against the complete development input.
///
/// # Panics
///
/// Fails on any changed row, invalid order or expansion of the embedded streams.
#[test]
fn building_index_identity() {
    prepare().unwrap();
    let index = catalog().unwrap();
    /// Restored bytes, scanner output and embedded stream for the same index.
    type Streams<'a> = (&'a [u8], &'a [u8], &'a [u8]);
    let inputs: [Streams<'_>; 4] = [
        (
            index.panels.as_flattened(),
            include_bytes!("../../data/door-panels.bin"),
            include_bytes!(concat!(env!("OUT_DIR"), "/panels.pack")),
        ),
        (
            index.runs.as_flattened(),
            include_bytes!("../../data/indoor-runs.bin"),
            include_bytes!(concat!(env!("OUT_DIR"), "/indoor.pack")),
        ),
        (
            index.doors.as_flattened(),
            include_bytes!("../../data/map-doors.bin"),
            include_bytes!(concat!(env!("OUT_DIR"), "/doors.pack")),
        ),
        (
            index.windows.as_flattened(),
            include_bytes!("../../data/window-floors.bin"),
            include_bytes!(concat!(env!("OUT_DIR"), "/windows.pack")),
        ),
    ];
    for (loaded, raw, packed) in inputs {
        assert!(loaded == raw);
        assert!(packed.len() < raw.len());
    }
}
