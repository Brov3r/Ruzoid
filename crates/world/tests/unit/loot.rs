//! Stable map profile codes, weighted distributions and initialization bounds.

use super::{ITEMS, Profile, VERSION, roll, roll_with_supplies, supplies};
use std::collections::HashSet;

/// Checks deterministic clock hours and the separate dresser stream.
///
/// # Panics
///
/// Fails if clocks are unreachable, ubiquitous or outside ten-minute buckets.
#[test]
fn alarm_clock_stream() {
    let mut schedules = HashSet::new();
    for seed in 0..512 {
        let draw = |profile| super::alarm_clock(seed, [1600, 3400, 0], 1, 0, profile);
        assert_eq!(draw(Profile::Kitchen), None);
        let alarm = draw(Profile::Dresser);
        assert_eq!(alarm, draw(Profile::Dresser));
        if let Some((hour, minute)) = alarm {
            assert!((0..23).contains(&hour));
            assert!((0..60).contains(&minute) && minute % 10 == 0);
        }
        schedules.insert(alarm);
    }
    assert!(schedules.contains(&None));
    assert!(schedules.len() > 2);
}

/// Verifies that each supported light occurs only in the general storage stream.
///
/// # Panics
///
/// Fails on an unsupported product or a missing light.
#[test]
fn flashlight_stream() {
    let mut keys = HashSet::new();
    for seed in 0..512 {
        let draw = |profile| super::flashlight(seed, [1600, 3400, 0], 1, 0, profile);
        assert_eq!(draw(Profile::Dresser), None);
        keys.insert(draw(Profile::Storage));
    }
    assert_eq!(
        keys,
        HashSet::from([None, Some("HandTorch"), Some("Torch")])
    );
}

/// All recognized profile bytes have stable meanings in persistent map metadata.
///
/// # Panics
///
/// Fails on code reuse, unknown-code acceptance or a stocked unsupported room.
#[test]
fn profile_codes_and_empty_rooms() {
    let profiles = [
        Profile::Wardrobe,
        Profile::Dresser,
        Profile::SchoolLocker,
        Profile::GymLocker,
        Profile::ClothingStore,
        Profile::Storage,
        Profile::Office,
        Profile::Laundry,
        Profile::Kitchen,
        Profile::Fridge,
        Profile::Bathroom,
    ];
    for (code, profile) in (1_u8..).zip(profiles) {
        assert_eq!(profile as u8, code);
        assert_eq!(Profile::try_from(code), Ok(profile));
        if profile == Profile::Fridge {
            for seed in 0..128 {
                assert!(roll(seed, [0; 3], 0, 0, profile, 32).is_empty());
            }
        }
    }
    for unknown in std::iter::once(0).chain(12..=u8::MAX) {
        assert!(Profile::try_from(unknown).is_err());
    }
}

/// Locks the version-one integer draws for a signed floor and multiple seeds.
///
/// # Panics
///
/// Fails on a change to the version, seed byte order, thresholds or selected keys.
#[test]
fn version_one_vectors() {
    assert_eq!(VERSION, 1);
    let tile = [10770, 10271, -1];
    assert!(roll(0, tile, 4, 0, Profile::SchoolLocker, 32).is_empty());
    assert_eq!(
        roll(1, tile, 4, 0, Profile::SchoolLocker, 32),
        ["Belt2", "Bag_Schoolbag", "Tshirt_PoloTINT"]
    );
    assert_eq!(
        roll(u64::MAX, tile, 4, 0, Profile::Wardrobe, 32),
        ["Shirt_HawaiianTINT", "Tshirt_PoloTINT"]
    );
    assert_eq!(
        roll(1234, tile, 4, 0, Profile::ClothingStore, 32),
        [
            "Shorts_LongDenim",
            "Shoes_Strapped",
            "Tshirt_WhiteLongSleeveTINT",
            "Skirt_Knees",
            "Shirt_FormalTINT",
            "Shoes_TrainerTINT",
        ]
    );
}

/// Distinguishes all address fields and preserves rolls across traversal orders.
///
/// # Panics
///
/// Fails if another slot shares an entire sequence or capacity changes early draws.
#[test]
fn independently_addressed_slots() {
    let mut sequences = HashSet::new();
    for (square, object, index) in [
        ([100, 200, 0], 0, 0),
        ([101, 200, 0], 0, 0),
        ([100, 201, 0], 0, 0),
        ([100, 200, 1], 0, 0),
        ([100, 200, 0], 1, 0),
        ([100, 200, 0], 0, 1),
        ([65535, 65535, -32], i16::MAX, i16::MAX),
        ([0, 0, 31], 0, 0),
    ] {
        let run = |seed, capacity| roll(seed, square, object, index, Profile::Wardrobe, capacity);
        let results: Vec<_> = (0..64).map(|seed| run(seed, 32)).collect();
        for (seed, full) in (0_u32..64).map(u64::from).zip(&results).rev() {
            assert_eq!(run(seed, 32), *full);
            assert_eq!(run(seed, 1), full[..full.len().min(1)]);
            assert!(run(seed, 0).is_empty());
        }
        assert!(sequences.insert(results));
    }
}

/// Unsupported map addresses never authorize initial contents.
///
/// # Panics
///
/// Fails if an invalid tile, object or slot generates an item.
#[test]
fn rejects_invalid_addresses() {
    for (square, object, index) in [
        ([-1, 0, 0], 0, 0),
        ([65536, 0, 0], 0, 0),
        ([0, -1, 0], 0, 0),
        ([0, 65536, 0], 0, 0),
        ([0, 0, -33], 0, 0),
        ([0, 0, 32], 0, 0),
        ([0; 3], -1, 0),
        ([0; 3], 0, -1),
    ] {
        for seed in 0..16 {
            assert!(roll(seed, square, object, index, Profile::Wardrobe, 32).is_empty());
        }
    }
}

/// Samples fixed seeds across all stocked profiles, including rare selections.
///
/// # Panics
///
/// Fails if a type is unreachable, a room selects excluded items, common and rare
/// weights invert, or a draw exceeds its profile limit or repeats an item.
#[test]
fn weighted_draws_have_bounded_variety() {
    let mut found = HashSet::new();
    let mut common = 0;
    let mut rare = 0;
    for (column, (empty_rate, maximum)) in [
        (20, 4),
        (25, 4),
        (35, 3),
        (30, 3),
        (10, 6),
        (65, 3),
        (70, 2),
        (40, 4),
        (35, 3),
        (100, 0),
        (30, 4),
    ]
    .into_iter()
    .enumerate()
    {
        let profile = Profile::try_from(u8::try_from(column + 1).unwrap()).unwrap();
        let mut empty = 0_i32;
        let mut largest = 0;
        for seed in 0..4096 {
            let items = roll(seed, [9000, 8000, 0], 10, 1, profile, u8::MAX);
            empty += i32::from(items.is_empty());
            largest = largest.max(items.len());
            for (position, &item) in items.iter().enumerate() {
                assert!(!items[..position].contains(&item));
                assert!(
                    ITEMS
                        .iter()
                        .any(|(key, row)| *key == item && row[column] > 0)
                );
                found.insert(item);
            }
            if profile == Profile::Dresser {
                common += usize::from(items.contains(&"Socks_Long"));
                rare += usize::from(items.contains(&"Necklace_Crucifix"));
            }
        }
        assert_eq!(largest, maximum);
        assert!((empty * 100 - empty_rate * 4096).abs() < 4 * 4096);
    }
    assert!(rare > 0 && common > 5 * rare);
    assert_eq!(found.len(), 54);
    assert!(found.contains("Bag_Schoolbag"));
}

/// Keeps food storage empty and restricts domestic drawers to appropriate supplies.
///
/// # Panics
///
/// Fails if a room misses an intended household item or draws from another category.
#[test]
fn household_supplies_match_the_room() {
    let kitchen = [
        "BottleOpener",
        "Corkscrew",
        "Spatula",
        "TinOpener",
        "Sponge",
    ];
    let bathroom = [
        "Comb",
        "Toothbrush",
        "Toothpaste",
        "Mirror",
        "Razor",
        "Sponge",
    ];
    for (profile, expected) in [
        (Profile::Kitchen, kitchen.as_slice()),
        (Profile::Bathroom, bathroom.as_slice()),
        (Profile::Fridge, &[]),
    ] {
        let found: HashSet<_> = (0..256)
            .flat_map(|seed| roll(seed, [1200, 3400, 0], 5, 0, profile, 32))
            .collect();
        assert_eq!(found, expected.iter().copied().collect());
    }
}

/// Checks room selection, retained version-one quantities and capacity prefixes.
///
/// # Panics
///
/// Fails on an unauthorized selection, a duplicated draw or an unreachable key.
#[test]
fn supplies_require_approved_types_and_respect_slot_limits() {
    let square = [1000, 2000, -1];
    let mut catalog: Vec<_> = (1..=11)
        .flat_map(|code| supplies(Profile::try_from(code).unwrap()).iter().copied())
        .collect();
    catalog.push("ExtraApprovedMaterial");
    catalog.sort_unstable();
    catalog.dedup();
    let mut available = HashSet::new();
    for code in 1..=11 {
        let profile = Profile::try_from(code).unwrap();
        let samples = if profile == Profile::Storage {
            32768
        } else {
            4096
        };
        for seed in 0..samples {
            let original = roll(seed, square, 1, 0, profile, 32);
            let empty: [&str; 0] = [];
            let draw =
                |capacity| roll_with_supplies(seed, square, 1, 0, profile, capacity, &catalog);
            assert_eq!(
                roll_with_supplies(seed, square, 1, 0, profile, 32, &empty),
                original
            );
            let items = draw(32);
            assert_eq!(items.len(), original.len());
            assert_eq!(items.get(1..), original.get(1..));
            assert_eq!(draw(1), items[..items.len().min(1)]);
            assert!(draw(0).is_empty());
            if items != original {
                let key = items[0];
                assert!(catalog.contains(&key) && !items[1..].contains(&key));
                assert!(profile == Profile::Storage || supplies(profile).contains(&key));
                available.insert(key);
            }
        }
    }
    assert_eq!(available, catalog.iter().copied().collect());
    for seed in 0..64 {
        assert_eq!(
            roll_with_supplies(seed, square, 1, 0, Profile::Office, 1, &["Rope"]),
            roll(seed, square, 1, 0, Profile::Office, 1)
        );
    }
}
