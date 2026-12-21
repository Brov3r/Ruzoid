//! Initial world invariants independent of networking and file formats.
use world::World;

/// Checks menu order, fallback behavior and independence of new region sets.
///
/// # Panics
///
/// Fails if a default region is missing or shares a mutable override.
#[test]
fn default_regions() {
    let mut regions = world::regions();
    let names = [
        "Muldraugh, KY",
        "West Point, KY",
        "Rosewood, KY",
        "Riverside, KY",
    ];
    assert_eq!(regions.len(), names.len());
    for ((name, jobs), expected) in regions.iter().zip(names) {
        assert_eq!(name, expected);
        assert!(jobs.iter().all(|(_, points)| points.len() == 1));
        let fallback = world::spawn(&regions, name, "base:unemployed", 0);
        assert!(fallback.is_some());
        assert_eq!(world::spawn(&regions, name, "base:carpenter", 1), fallback);
        for job in ["chef", "doctor"] {
            assert!(jobs.iter().any(|(key, _)| key == job));
            assert_eq!(
                world::spawn(&regions, name, &format!("base:{job}"), 0),
                fallback
            );
        }
    }
    let rule = world::SpawnRule {
        region: "Muldraugh, KY".into(),
        profession: Some("chef".into()),
        points: vec![[100, 200, 1]],
    };
    world::apply_spawns(&mut regions, &[rule]).unwrap();
    assert_eq!(
        world::spawn(&regions, "Muldraugh, KY", "base:chef", 0),
        Some([100.5, 200.5, 1.0])
    );
    assert_eq!(
        world::spawn(&world::regions(), "Muldraugh, KY", "base:chef", 0),
        Some([10770.5, 10271.5, 0.0])
    );
}

/// The same seed restores the same world and never shadows a vanilla station.
///
/// # Panics
///
/// Fails on invalid reset IDs, poison types or channel selection.
#[test]
fn persistent_choices() {
    for byte in 0..=u8::MAX {
        let seed = u64::from_le_bytes([byte; 8]);
        let world = World::new(seed, 123);
        assert_eq!(world, World::new(seed, 123));
        assert!((0..100_000_000).contains(&world.reset_id));
        assert!((88000..108000).contains(&world.frequency));
        assert_eq!(world.frequency % 200, 0);
        assert!(
            ![89400, 91200, 93200, 94200, 95000, 98000, 101200, 107600].contains(&world.frequency)
        );
        assert!((1..=5).any(|n| world.berry == format!("Base.BerryGeneric{n}")));
        assert!((1..=7).any(|n| world.mushroom == format!("Base.MushroomGeneric{n}")));
    }
}

/// A job-specific list wins even if a regional rule appears later.
///
/// # Panics
///
/// Fails on wrong priority, partial changes or accepted conflicting input.
#[test]
fn spawn_precedence_and_validation() {
    use world::{SpawnRule, apply_spawns};
    let mut regions = vec![(
        "Town".into(),
        vec![
            ("chef".into(), vec![[1, 2, 0]]),
            ("doctor".into(), vec![[3, 4, 0]]),
        ],
    )];
    let rule = |job: Option<&str>, point| SpawnRule {
        region: "Town".into(),
        profession: job.map(String::from),
        points: vec![point],
    };
    apply_spawns(
        &mut regions,
        &[rule(Some("chef"), [9, 8, 1]), rule(None, [7, 6, 0])],
    )
    .unwrap();
    let (_, jobs) = &regions[0];
    assert_eq!(jobs[0].1, [[9, 8, 1]]);
    assert_eq!(jobs[1].1, [[7, 6, 0]]);
    let saved = regions.clone();
    for bad in [
        rule(Some("unknown"), [1, 2, 3]),
        rule(None, [1, 2, 3]),
        rule(Some("chef"), [1, 2, 32]),
        rule(Some("chef"), [-1, 2, 0]),
    ] {
        assert!(apply_spawns(&mut regions, &[rule(None, [1, 2, 0]), bad]).is_err());
        assert_eq!(saved, regions);
    }
}

/// Spawn selection honors job lists, tile centers and signed floors.
///
/// # Panics
///
/// Fails on a lost override, unexpected fallback, invalid region or empty list.
#[test]
fn select_spawn() {
    let regions = vec![(
        "Town".into(),
        vec![
            ("chef".into(), vec![[1, 2, 3], [8, 9, -1]]),
            ("unemployed".into(), vec![[4, 5, 0]]),
            ("empty".into(), vec![]),
        ],
    )];
    assert_eq!(
        world::spawn(&regions, "Town", "base:chef", 3),
        Some([8.5, 9.5, -1.0])
    );
    assert_eq!(
        world::spawn(&regions, "Town", "base:other", 1),
        Some([4.5, 5.5, 0.0])
    );
    assert!(world::spawn(&regions, "Town", "base:empty", 0).is_none());
    assert!(world::spawn(&regions, "Other", "base:chef", 0).is_none());
    assert!(world::spawn(&regions, "Town", "mod:chef", 0).is_none());
}
