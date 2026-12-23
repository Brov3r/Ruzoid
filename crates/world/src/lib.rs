//! Ruzoid spawn regions, initial conditions and live player membership for Build 42.
//!
//! The caller owns persistence and advances the [simulation] clock.
//! Reopening the same world
//! with its saved seed and creation time preserves its reset identity.
//!
//! # Examples
//!
//! ```
//! use world::World;
//! let world = World::new(518, 1_800_000_000);
//! assert_eq!(world.last_wipe, 1_800_000_000);
//! assert_eq!(world.frequency % 200, 0);
//! ```
use serde::Deserialize;
use thiserror::Error;

pub mod furniture;
pub mod loot;
pub mod simulation;
pub mod storage;
pub mod visibility;

/// A profession name and the ordered XYZ positions available to it. See [regions].
pub type Profession = (String, Vec<[i32; 3]>);

/// Returns four independent region lists in the client's menu order.
///
/// Each region starts with a single tile shared by its default profession
/// lists. Use [apply_spawns] to customize a new set before serving it.
/// Other professions use the unemployed fallback in [spawn].
///
/// # Examples
///
/// ```
/// let regions = world::regions();
/// assert_eq!(world::spawn(&regions, "Muldraugh, KY", "base:unemployed", 0),
///            Some([10770.5, 10271.5, 0.0]));
/// ```
pub fn regions() -> Vec<(String, Vec<Profession>)> {
    [
        ("Muldraugh, KY", [10770, 10271, 0]),
        ("West Point, KY", [11308, 6671, 0]),
        ("Rosewood, KY", [7976, 11402, 0]),
        ("Riverside, KY", [5739, 5258, 0]),
    ]
    .into_iter()
    .map(|(name, point)| {
        let jobs = ["unemployed", "chef", "doctor"]
            .into_iter()
            .map(|job| (job.to_owned(), vec![point]))
            .collect();
        (name.to_owned(), jobs)
    })
    .collect()
}

/// Invalid spawn configuration. See [apply_spawns].
#[derive(Debug, Error)]
#[error("invalid spawn configuration: {0}")]
pub struct InvalidSpawn(
    /// A fixed diagnostic label without source content.
    &'static str,
);

/// Replacement spawn list for one region or profession. See [apply_spawns].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnRule {
    /// Exact region name including the state abbreviation.
    pub region: String,
    /// Exact job key or no key to replace the entire region.
    pub profession: Option<String>,
    /// Absolute XYZ tile coordinates, in selection order.
    pub points: Vec<[i32; 3]>,
}

/// Applies `rules` to the named `regions`, keeping the original menu order.
///
/// A profession rule takes precedence over its region rule regardless of
/// declaration order. Untouched professions keep their original points.
///
/// # Errors
///
/// Rejects unknown or duplicate targets, empty or oversized lists and
/// coordinates outside the local tile limits before changing any region.
///
/// # Examples
///
/// ```
/// use world::{apply_spawns, SpawnRule};
/// let mut regions = vec![("Town".into(), vec![("chef".into(), vec![[1, 2, 0]])])];
/// let rule = SpawnRule { region:"Town".into(), profession:None, points:vec![[3, 4, 0]] };
/// apply_spawns(&mut regions, &[rule])?;
/// assert_eq!(regions[0].1[0].1, [[3, 4, 0]]);
/// # Ok::<(), world::InvalidSpawn>(())
/// ```
pub fn apply_spawns(
    regions: &mut [(String, Vec<Profession>)],
    rules: &[SpawnRule],
) -> Result<(), InvalidSpawn> {
    let mut targets = std::collections::HashMap::new();
    for rule in rules {
        let Some((_, jobs)) = regions.iter().find(|(name, _)| name == &rule.region) else {
            return Err(InvalidSpawn("unknown spawn region"));
        };
        let job = rule.profession.as_deref();
        if job.is_some_and(|job| !jobs.iter().any(|(name, _)| name == job)) {
            return Err(InvalidSpawn("unknown spawn profession"));
        }
        if targets
            .insert((rule.region.as_str(), job), &rule.points)
            .is_some()
        {
            return Err(InvalidSpawn("duplicate spawn rule"));
        }
        if !(1..=64).contains(&rule.points.len())
            || rule.points.iter().any(|[x, y, z]| {
                !(0..=65535).contains(x) || !(0..=65535).contains(y) || !(-32..=31).contains(z)
            })
        {
            return Err(InvalidSpawn("spawn coordinates"));
        }
    }
    for (name, jobs) in regions {
        for (job, points) in jobs {
            if let Some(selected) = targets
                .get(&(name.as_str(), Some(job.as_str())))
                .or_else(|| targets.get(&(name.as_str(), None)))
            {
                points.clone_from(selected);
            }
        }
    }
    Ok(())
}

/// Returns an absolute tile center for `region` and `profession` in `regions`.
///
/// Use an independent `choice` for each new character. Missing profession
/// lists use the region's unemployed points. Returns `None` for an unknown
/// region, empty list or invalid tile. The floor is never offset.
///
/// # Examples
///
/// ```
/// let regions = vec![("Town".into(), vec![("unemployed".into(), vec![[2, 4, 1]])])];
/// assert_eq!(world::spawn(&regions, "Town", "base:chef", 0), Some([2.5,4.5,1.0]));
/// ```
pub fn spawn(
    regions: &[(String, Vec<Profession>)],
    region: &str,
    profession: &str,
    choice: usize,
) -> Option<[f32; 3]> {
    let (_, jobs) = regions.iter().find(|(name, _)| name == region)?;
    let key = profession.strip_prefix("base:")?;
    let (_, points) = jobs
        .iter()
        .find(|(job, _)| job.eq_ignore_ascii_case(key))
        .or_else(|| jobs.iter().find(|(job, _)| job == "unemployed"))?;
    let &[x, y, z] = points.get(choice.checked_rem(points.len())?)?;
    if !(-32..=31).contains(&z) {
        return None;
    }
    Some([
        f32::from(u16::try_from(x).ok()?) + 0.5,
        f32::from(u16::try_from(y).ok()?) + 0.5,
        f32::from(i16::try_from(z).ok()?),
    ])
}

/// Initial state of a new dedicated world. See the [crate example](crate).
#[derive(Debug, PartialEq, Eq)]
pub struct World {
    /// Nonnegative game reset identifier below 100 million.
    pub reset_id: i32,
    /// Unix creation time in seconds.
    pub last_wipe: u32,
    /// Emergency broadcast frequency in kHz.
    pub frequency: u32,
    /// Poisonous berry item type including the Base namespace.
    pub berry: String,
    /// Poisonous mushroom item type including the Base namespace.
    pub mushroom: String,
}

/// Initial conditions derived entirely from the persisted world identity.
impl World {
    /// Derives persistent choices from the caller's `seed` and Unix `last_wipe` seconds.
    ///
    /// The channel follows the vanilla tuning grid and skips the fixed stations
    /// in RadioData.xml. The seed mapping belongs to Ruzoid. See [World].
    pub fn new(seed: u64, last_wipe: u32) -> Self {
        let [a, b, c, d, berry, mushroom, f, g] = seed.to_le_bytes();
        let mut frequency = 88000 + 200 * (u32::from(u16::from_le_bytes([f, g])) % 100);
        while matches!(
            frequency,
            89400 | 91200 | 93200 | 94200 | 95000 | 98000 | 101200 | 107600
        ) {
            frequency += 200;
        }
        Self {
            reset_id: i32::from_le_bytes([a, b, c, d]).rem_euclid(100_000_000),
            last_wipe,
            frequency,
            berry: format!("Base.BerryGeneric{}", berry % 5 + 1),
            mushroom: format!("Base.MushroomGeneric{}", mushroom % 7 + 1),
        }
    }
}
