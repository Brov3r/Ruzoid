//! Deterministic construction rolls on approved general storage profiles.

use std::collections::BTreeSet;
use world::loot::{Profile, construction};

/// Checks profile isolation, determinism and availability of every complete bundle.
///
/// # Panics
///
/// Fails on an unreviewed draw, missing outcome or repeat with a different result.
#[test]
fn supplies_are_addressed_and_complete() {
    let mut observed = BTreeSet::new();
    for seed in 0..1024 {
        let roll = |object, profile| construction(seed, [15, 27, -1], object, 0, profile);
        for profile in 1..=11 {
            let profile = Profile::try_from(profile).unwrap();
            if profile != Profile::Storage {
                assert_eq!(roll(1, profile), None);
            }
        }
        let bundle = roll(1, Profile::Storage);
        assert_eq!(bundle, roll(1, Profile::Storage));
        observed.insert(bundle);
    }
    let expected: [Option<(&[&str], u16)>; 6] = [
        None,
        Some((&["Hammer"], 1500)),
        Some((&["Crowbar"], 2000)),
        Some((&["Sledgehammer"], 6000)),
        Some((&["Sledgehammer2"], 6000)),
        Some((
            &["Plank", "Plank", "Nails", "Nails", "Nails", "Nails"],
            6200,
        )),
    ];
    assert_eq!(observed, BTreeSet::from(expected));
    assert!((0..256).any(|seed| {
        construction(seed, [15, 27, -1], 1, 0, Profile::Storage)
            != construction(seed, [15, 27, -1], 2, 0, Profile::Storage)
    }));
}
