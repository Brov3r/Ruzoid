//! Initial version-253 player saves for a dedicated no-Steam server.
//!
//! The same encoded player belongs in the primary profile and in the
//! creation reply. Reuse it to preserve the assigned inventory identities.
//!
//! # Examples
//!
//! ```
//! use protocol::{character::{Definitions, initial, created}, create::CreatePlayer, login::Error};
//! fn create(body: &[u8], definitions: &Definitions) -> Result<Vec<u8>, Error> {
//!     let request = CreatePlayer::decode(body)?;
//!     let character = initial(&request, [10745.5, 9412.5, 0.0], definitions)?;
//!     created(&character)
//! }
//! ```

use crate::{
    create::{CreatePlayer, Descriptor, Reader, WornItem},
    login::{Error, PlayerSlot},
};
use std::{
    collections::{HashMap, HashSet},
    hash::{BuildHasher, RandomState},
};

/// Owned items and mutable equipment from a validated player save. See [Inventory].
pub use crate::connected::appearance::{
    Alarm, Clothing, ConstructionTool, Inventory, VitalsRevision,
};

mod medicine;
mod plain;
mod progress;
/// Checked dictionary lookups for [`Definitions::register_plain`].
pub use plain::PlainItems;

/// Plain nonwearable loot in dictionary order, with weight in tenths of a unit.
///
/// Each pair contains the short item key and unequipped weight. Append new
/// entries to preserve saved registry indices. See [`Clothing::loot`].
///
/// # Examples
///
/// ```
/// use protocol::character::HOUSEHOLD_ITEMS;
/// assert!(HOUSEHOLD_ITEMS.contains(&("Comb", 2)));
/// ```
pub const HOUSEHOLD_ITEMS: &[(&str, u16)] = &[
    ("Comb", 2),
    ("Toothbrush", 2),
    ("Toothpaste", 3),
    ("Mirror", 10),
    ("Razor", 2),
    ("Sponge", 1),
    ("BottleOpener", 2),
    ("Corkscrew", 2),
    ("Spatula", 6),
    ("TinOpener", 6),
];

/// Returns the weight in tenths of a unit for a supported plain item `kind`.
pub(super) fn household_weight(kind: &str) -> Option<u16> {
    HOUSEHOLD_ITEMS
        .iter()
        .find_map(|&(key, weight)| (key == kind).then_some(weight))
}

/// Maximum record fitting 64 reliable fragments with the profile wrapper.
pub(super) const MAX_SAVE: usize = 32768;

/// Number of healthy body parts and corresponding thermal nodes.
const PARTS: i32 = 17;

/// Benefits granted by a trusted game definition. See [initial].
#[derive(Default)]
pub struct Benefits {
    /// Signed initial level changes keyed by the exact game perk ID.
    pub boosts: Vec<(String, i32)>,
    /// Recipe names known immediately after creation.
    pub recipes: Vec<String>,
}

/// Trusted build metadata used for editor requests and saved items. See [initial].
#[derive(Default)]
pub struct Definitions {
    /// Short item type to dictionary ID, clothing visual name and canonical body location.
    /// Both strings are empty for [`HOUSEHOLD_ITEMS`], [clocks](Alarm),
    /// [tools](ConstructionTool) and [cartons](Clothing::carton).
    pub clothing: HashMap<String, (i16, String, String)>,
    /// Additional nonwearable supplies with catalog weights, outside the editor.
    pub plain: PlainItems,
    /// Covered part counts for registered pristine cotton garments, by dictionary ID.
    pub cotton_parts: HashMap<i16, u8>,
    /// Profession definitions keyed by namespaced resource location.
    pub professions: HashMap<String, Benefits>,
    /// Trait definitions keyed by namespaced resource location.
    pub traits: HashMap<String, Benefits>,
}

/// Big-endian fields assembled in one owned player or garment record.
#[derive(Default)]
struct Save(
    /// Serialized bytes so far.
    Vec<u8>,
);

/// Fixed-width and bounded string fields used by the save format.
impl Save {
    /// Appends `value` as a signed 32-bit integer.
    fn int(&mut self, value: i32) {
        self.0.extend(value.to_be_bytes());
    }

    /// Appends the IEEE 754 representation of `value`.
    fn float(&mut self, value: f32) {
        self.0.extend(value.to_be_bytes());
    }

    /// Writes each entry in `values` as a binary32 number in order.
    fn floats<const N: usize>(&mut self, values: [f32; N]) {
        for v in values {
            self.float(v);
        }
    }

    /// Appends a byte or entry `count` encoded as a nonnegative short.
    ///
    /// # Errors
    ///
    /// Rejects counts outside the signed 16-bit range.
    fn short(&mut self, count: usize) -> Result<(), Error> {
        self.0.extend(
            i16::try_from(count)
                .map_err(|_| Error::Length)?
                .to_be_bytes(),
        );
        Ok(())
    }

    /// Appends a nonnegative `count` as a 32-bit word.
    ///
    /// # Errors
    ///
    /// Rejects sizes that exceed the signed 32-bit range.
    fn count(&mut self, count: usize) -> Result<(), Error> {
        self.int(i32::try_from(count).map_err(|_| Error::Length)?);
        Ok(())
    }

    /// Appends `text` with a signed UTF-8 byte count.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable lengths and records larger than the transport budget.
    fn utf(&mut self, text: &str) -> Result<(), Error> {
        if self.0.len().saturating_add(text.len()) > MAX_SAVE {
            return Err(Error::Length);
        }
        self.short(text.len())?;
        self.0.extend(text.as_bytes());
        Ok(())
    }

    /// Records the awake state and 24 ordered statistics, including current `panic`.
    fn stats(&mut self, panic: f32) {
        self.0.push(0);
        self.float(-1.0);
        for stat in 0..24 {
            self.float(match stat {
                3 | 10 | 15 => 1.0,
                13 => panic,
                18 => 37.0,
                _ => 0.0,
            });
        }
    }

    /// Records an awake player with healthy body parts and resting temperatures.
    fn health(&mut self) {
        self.stats(0.0);
        for _ in 0..PARTS {
            self.0.extend([0; 8]);
            self.float(100.0);
            self.0.push(0);
            self.floats([0.0; 7]);
            self.0.extend([0, 1, 0]);
            self.float(0.0);
            self.0.extend([1, 1]);
            self.float(0.0);
            self.0.extend([0, 0]);
            self.float(0.0);
            self.0.push(0);
            self.float(0.0);
            self.0.extend([0; 4]); // Empty splint and bandage strings.
            self.floats([0.0; 6]);
        }
        self.thermal();
    }

    /// Writes the starting global body status and thermoregulator.
    fn thermal(&mut self) {
        self.float(0.0);
        self.0.push(0);
        self.float(0.0);
        self.int(-1);
        self.0.push(0);
        self.floats([0.0, 0.0, 0.0, -1.0, -1.0, 0.0]);
        self.0.push(1);
        self.floats([37.0, 1.5, 1.5, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
        self.int(PARTS);
        for part in 0..PARTS {
            self.int(part);
            self.floats([37.0, 33.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        }
    }

    /// Writes the starting `traits`, trusted `skills` and `recipes` before equipment.
    ///
    /// Returns the absolute offset immediately after the XP multiplier table.
    ///
    /// # Errors
    ///
    /// Rejects invalid counts, levels or identifiers and oversized saves.
    fn experience(
        &mut self,
        traits: &[&str],
        skills: &[(&str, i32)],
        recipes: &[&str],
    ) -> Result<usize, Error> {
        self.count(traits.len())?;
        for name in traits {
            self.utf(name)?;
        }
        self.float(0.0);
        self.int(0);
        self.int(0);
        self.count(skills.len())?;
        for &(name, level) in skills {
            self.utf(name)?;
            self.float(xp(name, level)?);
        }
        self.count(skills.len())?;
        for &(name, level) in skills {
            self.utf(name)?;
            self.int(level);
        }
        self.int(0); // No timed XP multipliers.
        let xp_end = self.0.len();
        self.int(-1);
        self.int(-1);
        self.0.push(0);
        self.floats([0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        self.int(0);
        self.float(0.0);
        self.count(recipes.len())?;
        for recipe in recipes {
            self.utf(recipe)?;
        }
        self.int(0);
        self.floats([0.0, -1.0, -1.0]);
        self.0.extend([0; 15]); // No cheat, stealth or drag-down state.
        self.int(0);
        self.int(0);
        self.0.extend(0i64.to_be_bytes());
        self.int(0);
        Ok(xp_end)
    }

    /// Writes worn `locations` by inventory index, initial `weight` in kg and `voice`.
    ///
    /// # Errors
    ///
    /// Rejects invalid location strings, inventory counts and indices.
    fn player(&mut self, locations: &[&str], weight: f32, voice: u8) -> Result<(), Error> {
        self.0.extend(0.0f64.to_be_bytes());
        self.int(0);
        self.0
            .push(u8::try_from(locations.len()).map_err(|_| Error::Length)?);
        for (index, location) in locations.iter().enumerate() {
            self.utf(location)?;
            self.short(index)?;
        }
        self.0.extend([0xff; 4]); // Both i16 hand indices are absent.
        self.int(0);
        self.floats([800.0, 0.0, 0.0, 0.0, weight]);
        self.0.push(0);
        self.utf("")?;
        self.floats([1.0; 3]);
        self.utf("")?;
        self.0.extend([1, 0, 1]);
        self.int(0);
        self.0.push(0);
        self.int(0); // Empty mechanics map.
        for _ in 0..5 {
            self.int(0);
        } // Empty fitness collections.
        self.short(0)?;
        self.short(0)?;
        self.0.push(voice);
        self.int(0);
        Ok(())
    }
}

/// Returns cumulative experience for `perk` at the granted `level`.
///
/// # Errors
///
/// Rejects a level outside zero through ten.
fn xp(perk: &str, level: i32) -> Result<f32, Error> {
    let steps = if matches!(perk, "Strength" | "Fitness") {
        [
            1000.0, 2000.0, 4000.0, 6000.0, 12000.0, 20000.0, 40000.0, 60000.0, 80000.0, 100000.0,
        ]
    } else {
        [
            50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0,
        ]
    };
    let n = usize::try_from(level).map_err(|_| Error::Field)?;
    Ok(steps.get(..n).ok_or(Error::Field)?.iter().sum::<f32>() * 1.5)
}

/// Returns the initial weight in kg after applying the selected `traits`.
fn weight(traits: &[&str]) -> f32 {
    let mut kg = 80.0;
    for (name, value) in [
        ("base:emaciated", 50.0),
        ("base:very underweight", 60.0),
        ("base:underweight", 70.0),
        ("base:overweight", 95.0),
        ("base:obese", 105.0),
    ] {
        if traits.contains(&name) {
            kg = value;
        }
    }
    kg
}

/// Converts a normalized tint `channel` to the game's unsigned RGB byte.
///
/// # Errors
///
/// Rejects non-finite or out-of-range color values.
fn tint(channel: f32) -> Result<u8, Error> {
    if !(0.0..=1.0).contains(&channel) {
        return Err(Error::Field);
    }
    let scaled = channel * 255.0;
    (0..=u8::MAX)
        .rev()
        .find(|&n| f32::from(n) <= scaled)
        .ok_or(Error::Field)
}

/// Encodes pristine clothing of short type `kind` with instance `id`.
///
/// The dictionary supplies `registry` and `asset`. The two `textures` are the
/// base and alternate indices. The visual uses the RGB channels of `color`.
///
/// # Errors
///
/// Rejects invalid dictionary IDs, visual fields, texture variants or string lengths.
pub(super) fn garment(
    kind: &str,
    id: i32,
    registry: i16,
    asset: &str,
    textures: [i32; 2],
    color: [f32; 4],
) -> Result<Vec<u8>, Error> {
    if registry < 0 || asset.is_empty() {
        return Err(Error::Field);
    }
    let mut save = Save::default();
    save.0.extend(registry.to_be_bytes());
    save.0.push(0xff);
    save.int(id);
    save.0.push(0x48);
    let mut flags = 1 | 8;
    let [base, choice] = textures;
    if base != -1 {
        flags |= 2;
    }
    if choice != -1 {
        flags |= 4;
    }
    save.0.push(flags);
    save.utf(&format!("Base.{kind}"))?;
    save.utf("")?;
    save.utf(asset)?;
    let [red, green, blue, _] = color;
    save.0.extend([tint(red)?, tint(green)?, tint(blue)?]);
    for index in textures {
        if index != -1 {
            if !(0..=127).contains(&index) {
                return Err(Error::Field);
            }
            save.0.push(u8::try_from(index).map_err(|_| Error::Field)?);
        }
    }
    save.float(0.0);
    save.0.extend([0; 6]);
    save.int(0x02002000);
    save.float(0.0);
    save.0.push(0x10);
    save.float(2.0);
    Ok(save.0)
}

/// Returns whether two distinct canonical human locations `a` and `b` exclude each other.
///
/// Build 42.23.0 permits skinny trousers under a long skirt. Same-slot
/// replacement is checked independently by the owner of the wear decision.
pub(super) fn exclusive(a: &str, b: &str) -> bool {
    let dress = |slot: &str| matches!(slot, "base:dress" | "base:longdress");
    let shirt = |slot: &str| matches!(slot, "base:shirt" | "base:shortsleeveshirt");
    let lower = |slot: &str| {
        dress(slot)
            || matches!(
                slot,
                "base:pants"
                    | "base:pants_skinny"
                    | "base:shortpants"
                    | "base:shortsshort"
                    | "base:skirt"
                    | "base:longskirt"
            )
    };
    if a == b
        || matches!(
            (a, b),
            ("base:pants_skinny", "base:longskirt") | ("base:longskirt", "base:pants_skinny")
        )
    {
        return false;
    }
    (lower(a) && lower(b)) || (dress(a) && shirt(b)) || (dress(b) && shirt(a))
}

/// Records distinct garments from `worn` in `save` using the server's `definitions`.
///
/// Returns canonical equipment locations in inventory order.
///
/// # Errors
///
/// Rejects unregistered clothing, duplicate locations, invalid visual data
/// and impossible counts. Discard the partial save on failure.
fn inventory<'a>(
    save: &mut Save,
    worn: &[WornItem<'_>],
    definitions: &'a Definitions,
) -> Result<Vec<&'a str>, Error> {
    if worn.len() > 127 {
        return Err(Error::Length);
    }
    save.utf("none")?;
    save.0.push(1);
    save.short(worn.len())?;
    let mut locations: Vec<&str> = Vec::with_capacity(worn.len());
    // Allocate a contiguous local ID range with a randomized positive base.
    let [a, b, c, d, ..] = RandomState::new().hash_one(worn.len()).to_be_bytes();
    let base = i32::from_be_bytes([a & 0x7f, b, c, d & 0x80]);
    for (index, item) in worn.iter().enumerate() {
        let (registry, asset, location) =
            definitions.clothing.get(item.kind).ok_or(Error::Field)?;
        if location.is_empty()
            || locations
                .iter()
                .any(|&old| old == location || exclusive(old, location))
        {
            return Err(Error::Field);
        }
        locations.push(location.as_str());
        let id = base + i32::try_from(index).map_err(|_| Error::Length)? + 1;
        let record = garment(
            item.kind,
            id,
            *registry,
            asset,
            [item.base_texture, item.texture_choice],
            item.tint,
        )?;
        save.int(1);
        save.count(record.len())?;
        save.0.extend(record);
        if save.0.len() > MAX_SAVE {
            return Err(Error::Length);
        }
    }
    save.0.push(0);
    save.int(50);
    Ok(locations)
}

/// Starting benefits borrowed from the world's definitions for `'a`.
struct Grants<'a> {
    /// Perk identifiers and levels after applying the starting adjustments.
    skills: Vec<(&'a str, i32)>,
    /// Unique recipes in the order they were granted.
    recipes: Vec<&'a str>,
}

/// Computes the benefits of `profession` and `traits` using trusted `definitions`.
///
/// # Errors
///
/// Rejects unknown definitions and overflowing adjustments.
fn grants<'a>(
    profession: &str,
    traits: &[&str],
    definitions: &'a Definitions,
) -> Result<Grants<'a>, Error> {
    let mut skills = vec![("Strength", 5i32), ("Fitness", 5i32)];
    let mut recipes = Vec::new();
    let mut known = HashSet::new();
    let profession = definitions
        .professions
        .get(profession)
        .ok_or(Error::Field)?;
    let traits = traits
        .iter()
        .map(|name| definitions.traits.get(*name).ok_or(Error::Field));
    for granted in std::iter::once(Ok(profession)).chain(traits) {
        let granted = granted?;
        for (perk, adjustment) in &granted.boosts {
            if let Some((_, level)) = skills.iter_mut().find(|(id, _)| *id == perk.as_str()) {
                *level = level.checked_add(*adjustment).ok_or(Error::Field)?;
            } else {
                skills.push((perk.as_str(), *adjustment));
            }
        }
        for name in &granted.recipes {
            if known.insert(name.as_str()) {
                recipes.push(name.as_str());
            }
        }
    }

    for (_, level) in &mut skills {
        *level = (*level).clamp(0, 10);
    }
    Ok(Grants { skills, recipes })
}

/// Verified parts of a character body separated by the adjustable equipment table.
#[derive(Clone)]
pub(super) struct Body {
    /// Private health and wound fields in Build 42 anatomy order.
    pub(super) parts: Box<[crate::vitals::Part; 17]>,
    /// Full body including thermal state inside `before`, excluding stats and XP.
    pub(super) damage: std::ops::Range<usize>,
    /// Health and XP up to the two i32 hand indices.
    pub(super) before: Vec<u8>,
    /// Validated fields between the i32 hands and the survival counter.
    pub(super) history: Vec<u8>,
    /// In-game hours accumulated by this survivor during active membership.
    pub(super) hours: f64,
    /// Player settings after the two i16 hand indices through the voice byte.
    pub(super) after: Vec<u8>,
    /// Completed recipes in the original save order.
    pub(super) crafts: progress::History,
    /// Ordered indices into the independently validated inventory.
    pub(super) worn: Vec<usize>,
    /// Public XP, without any health or equipment fields.
    pub(super) experience: Vec<u8>,
}

/// Verifies a Ruzoid save `tail` starting at health and isolates its equipment.
///
/// The `descriptor` and inventory `locations` must agree with the tail and
/// the trusted `definitions`. The caller checks the profession and all
/// distinct traits with `allows`. Matching the generated records keeps the exact
/// layout in one place and excludes private stats and equipment indices.
/// Returns the validated body and its primary and secondary root inventory
/// indices. Empty hands are absent and both hands can reference one item.
///
/// # Errors
///
/// Rejects unsupported health state, malformed or repeated traits, mismatched
/// boosts, stale definitions, invalid wear indices, inconsistent hand references
/// and incomplete or trailing data.
pub(super) fn verified_xp(
    tail: &[u8],
    descriptor: &Descriptor<'_>,
    locations: &[&str],
    definitions: &Definitions,
    allows: impl FnOnce(&str, &[&str]) -> bool,
) -> Result<(Body, [Option<usize>; 2]), Error> {
    let mut save = Save::default();
    save.stats(0.0);
    let damage_start = save.0.len();
    let (stats, mut damage) = tail.split_at_checked(damage_start).ok_or(Error::Length)?;
    let parts = crate::vitals::Part::saved(&mut damage).map_err(|_| Error::Field)?;
    save.0.clear();
    save.thermal();
    let progress = damage.strip_prefix(save.0.as_slice()).ok_or(Error::Field)?;
    let mut reader = Reader(progress);
    let count = reader.int()?;
    if !(0..=64).contains(&count) {
        return Err(Error::Length);
    }
    let mut traits = Vec::new();
    for _ in 0..count {
        let name = reader.resource()?;
        if traits.contains(&name) {
            return Err(Error::Field);
        }
        traits.push(name);
    }
    if !allows(descriptor.profession, &traits) {
        return Err(Error::Field);
    }
    let treatments = medicine::check_stats(stats, &parts, traits.contains(&"base:hemophobic"))?;
    let Grants { skills, recipes } = grants(descriptor.profession, &traits, definitions)?;
    if !descriptor
        .boosts
        .iter()
        .copied()
        .eq(skills.iter().map(|&(name, level)| (name, level.min(3))))
    {
        return Err(Error::Field);
    }
    save.0.clear();
    let end = save.experience(&traits, &skills, &recipes)?;
    // The empty table gives us an independent reference for the invariant
    // fields surrounding the count, after f64 hours and i32 kills.
    let before_count = save.0.len() + 12;
    save.player(&[], weight(&traits), descriptor.voice_type)?;
    let (leading, rest) = save.0.split_at_checked(before_count).ok_or(Error::Length)?;
    let (experience, equipment) = leading.split_at_checked(end).ok_or(Error::Length)?;
    let experience = medicine::verified(experience, &parts, treatments)?;
    let history = equipment
        .get(8..equipment.len().saturating_sub(12))
        .ok_or(Error::Length)?;
    let after = rest
        .get(5..rest.len().saturating_sub(4))
        .ok_or(Error::Length)?;
    let mut list = Reader(
        progress
            .strip_prefix(experience.as_slice())
            .ok_or(Error::Field)?,
    );
    let before = list.consumed(tail)?.to_vec();
    let mut hands = [None; 2];
    for hand in &mut hands {
        let index = list.int()?;
        if index != -1 {
            let index = usize::try_from(index).map_err(|_| Error::Index)?;
            if index >= locations.len() {
                return Err(Error::Index);
            }
            *hand = Some(index);
        }
    }
    if list.bytes(history.len())? != history {
        return Err(Error::Field);
    }
    let hours = f64::from_be_bytes(crate::login::take(&mut list.0)?);
    if !hours.is_finite() || hours.is_sign_negative() || list.int()? != 0 {
        return Err(Error::Field);
    }
    let [count] = crate::login::take(&mut list.0)?;
    let count = usize::from(count);
    if count > locations.len() {
        return Err(Error::Length);
    }
    let mut worn = Vec::with_capacity(count);
    let mut occupied = HashSet::new();
    for _ in 0..count {
        let location = list.text()?;
        let index = usize::from(u16::from_be_bytes(crate::login::take(&mut list.0)?));
        if location.is_empty()
            || locations.get(index) != Some(&location)
            || hands.contains(&Some(index))
            || worn.last().is_some_and(|last| *last >= index)
            || !occupied.insert(location)
        {
            return Err(Error::Field);
        }
        worn.push(index);
    }
    // Ruzoid writes exactly one item per group in root inventory order.
    // The later indices must therefore agree with the first pair.
    for hand in hands {
        let saved = i16::from_be_bytes(crate::login::take(&mut list.0)?);
        if saved < -1 || usize::try_from(saved).ok() != hand {
            return Err(Error::Index);
        }
    }
    if list.bytes(after.len())? != after {
        return Err(Error::Field);
    }
    let crafts = progress::History::read(list, hours)?;
    Ok((
        Body {
            parts,
            damage: damage_start..tail.len() - progress.len(),
            before,
            history: history.to_vec(),
            hours,
            after: after.to_vec(),
            crafts,
            worn,
            experience,
        },
        hands,
    ))
}

/// Builds the primary player's save from a decoded `request` and trusted `definitions`.
///
/// Supply the server-selected `position` with X and Y already centered on the
/// tile and the Z floor unchanged. Store the returned bytes before passing the
/// same player to [created]. Client-supplied skill bonuses never grant levels.
/// See the [module example](crate::character).
///
/// # Errors
///
/// Rejects unknown definitions, unsupported slots, invalid coordinates,
/// unrepresentable fields, conflicting equipment, schoolbags, furniture or
/// plain items requested as starter clothing and saves larger than 32 KiB.
pub fn initial(
    request: &CreatePlayer<'_>,
    position: [f32; 3],
    definitions: &Definitions,
) -> Result<Vec<u8>, Error> {
    if request.slot != PlayerSlot(0) {
        return Err(Error::Index);
    }
    if request.worn.iter().any(|item| {
        matches!(item.kind, "Bag_Schoolbag" | "Moveable")
            || household_weight(item.kind).is_some()
            || definitions.plain.registry(item.kind).is_some()
    }) {
        return Err(Error::Field);
    }
    let [x, y, z] = position;
    if !(0.0..65536.0).contains(&x) || !(0.0..65536.0).contains(&y) || !(-32.0..=31.0).contains(&z)
    {
        return Err(Error::Field);
    }
    let Grants { skills, recipes } = grants(request.profession, &request.traits, definitions)?;
    let mut save = Save(vec![1, 1]);
    save.floats([0.0, 0.0, x, y, z]);
    save.int(5);
    save.0.extend([0, 1]);
    save.0.extend(request.before_boosts);
    save.count(skills.len())?;
    for (perk, level) in &skills {
        save.utf(perk)?;
        save.int((*level).min(3));
    }
    save.0.extend(request.after_boosts);
    save.0.extend(request.visual);
    let locations = inventory(&mut save, &request.worn, definitions)?;
    save.health();
    save.experience(&request.traits, &skills, &recipes)?;
    save.player(&locations, weight(&request.traits), request.voice_type)?;
    if save.0.len() > MAX_SAVE {
        return Err(Error::Length);
    }
    Ok(save.0)
}

/// Wraps an existing version-253 `character` for ordered CreatePlayer delivery.
///
/// Supply only a server-generated [initial] result. This checks framing size,
/// not the internal structure. See the [module example](crate::character).
///
/// # Errors
///
/// Rejects an empty save or one over 32 KiB.
pub fn created(character: &[u8]) -> Result<Vec<u8>, Error> {
    if character.is_empty() || character.len() > MAX_SAVE {
        return Err(Error::Length);
    }
    let mut out = Vec::with_capacity(character.len() + 4);
    out.extend([0x86, 0, 5, 0]);
    out.extend(character);
    Ok(out)
}
