//! Deterministic initial clothing and household loot for server-owned map containers.
//!
//! These weights are Ruzoid policy. A location has its own sequence so loading
//! another chunk or changing the iteration order cannot advance its rolls.
//! The caller persists initialization even for an empty result. Assigning
//! instance IDs and saving contents belong to the authoritative inventory owner.
//!
//! # Examples
//!
//! ```
//! use world::loot::{Profile, roll};
//! let profile = Profile::try_from(3)?;
//! let items = roll(1234, [10770, 10271, 0], 4, 0, profile, 2);
//! assert!(items.len() <= 2);
//! assert_eq!(items, roll(1234, [10770, 10271, 0], 4, 0, profile, 2));
//! # Ok::<(), world::loot::UnknownProfile>(())
//! ```

/// Version of the seed mapping, item order, weights and draw policy.
///
/// Bump this when any of those change. Existing initialized containers keep
/// their saved items. See the [module example](crate::loot).
pub const VERSION: u8 = 1;

/// Version of the independent catalog substitution pass in [`roll_with_supplies`].
///
/// The first generation of loot remains reproducible with [`roll`]. The
/// substitution pass preserves the empty chance, draw count and slot capacity.
pub const SUPPLIES_VERSION: u8 = 1;

/// Persistent profile codes for generated map metadata.
///
/// The server chooses a profile from the room and storage type before any
/// client opens the container. See the [module example](crate::loot).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Profile {
    /// Household hanging clothes and shoes.
    Wardrobe = 1,
    /// Folded clothing, socks and small accessories.
    Dresser = 2,
    /// School storage with casual clothes and a chance of a backpack.
    SchoolLocker = 3,
    /// Sports clothing, footwear and caps.
    GymLocker = 4,
    /// Retail clothing racks with more stock than household storage.
    ClothingStore = 5,
    /// General storage, often empty.
    Storage = 6,
    /// Office storage with reading glasses and formal attire.
    Office = 7,
    /// Laundry with common washable clothing.
    Laundry = 8,
    /// Kitchen drawers with openers, cleaning supplies and cooking utensils.
    Kitchen = 9,
    /// Refrigerators stay empty until food is supported.
    Fridge = 10,
    /// Bathroom storage with grooming and cleaning supplies.
    Bathroom = 11,
}

/// Unrecognized map profile code. See the [module example](crate::loot).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown loot profile {0}")]
pub struct UnknownProfile(
    /// Original code that failed validation.
    u8,
);

/// Validates the stable profile byte in server map metadata.
impl TryFrom<u8> for Profile {
    /// Carries the unsupported code for diagnostics.
    type Error = UnknownProfile;

    /// Resolves `code` without mapping unknown rooms to a stocked profile.
    ///
    /// # Errors
    ///
    /// Rejects zero and codes outside the enumerated map profiles.
    fn try_from(code: u8) -> Result<Self, Self::Error> {
        match code {
            1 => Ok(Self::Wardrobe),
            2 => Ok(Self::Dresser),
            3 => Ok(Self::SchoolLocker),
            4 => Ok(Self::GymLocker),
            5 => Ok(Self::ClothingStore),
            6 => Ok(Self::Storage),
            7 => Ok(Self::Office),
            8 => Ok(Self::Laundry),
            9 => Ok(Self::Kitchen),
            10 => Ok(Self::Fridge),
            11 => Ok(Self::Bathroom),
            _ => Err(UnknownProfile(code)),
        }
    }
}

/// Relative weights in profile code order from wardrobe through bathroom.
///
/// Zero excludes an item from a profile. Each row corresponds to one
/// short dictionary key and can be selected at most once per container.
const ITEMS: [(&str, [u8; 11]); 54] = [
    ("Belt2", [8, 6, 3, 0, 6, 5, 6, 0, 0, 0, 0]),
    ("Tshirt_PoloTINT", [8, 6, 7, 3, 6, 3, 2, 5, 0, 0, 0]),
    ("Socks_Long", [5, 20, 6, 12, 4, 4, 0, 18, 0, 0, 0]),
    ("Shoes_TrainerTINT", [6, 0, 5, 15, 5, 6, 0, 0, 0, 0, 0]),
    ("Skirt_Long", [6, 0, 1, 0, 5, 2, 1, 3, 0, 0, 0]),
    ("Shirt_CropTopTINT", [4, 4, 2, 4, 5, 2, 0, 4, 0, 0, 0]),
    ("Shirt_FormalTINT", [12, 1, 0, 0, 7, 4, 15, 4, 0, 0, 0]),
    ("Socks_Ankle", [4, 20, 6, 14, 4, 4, 0, 18, 0, 0, 0]),
    ("Shoes_Strapped", [4, 0, 1, 0, 4, 3, 1, 0, 0, 0, 0]),
    ("Skirt_Mini", [4, 2, 3, 0, 5, 2, 0, 2, 0, 0, 0]),
    ("Trousers_Denim", [12, 4, 6, 0, 9, 8, 0, 6, 0, 0, 0]),
    (
        "Trousers_DefaultTEXTURE_TINT",
        [10, 4, 4, 0, 8, 6, 8, 5, 0, 0, 0],
    ),
    ("Shorts_LongDenim", [6, 4, 5, 1, 5, 4, 0, 5, 0, 0, 0]),
    ("Shorts_ShortDenim", [5, 4, 4, 2, 4, 3, 0, 4, 0, 0, 0]),
    ("Shorts_ShortFormal", [3, 2, 1, 0, 3, 1, 1, 2, 0, 0, 0]),
    ("Shoes_Random", [5, 0, 1, 0, 5, 5, 4, 0, 0, 0, 0]),
    (
        "Tshirt_DefaultTEXTURE_TINT",
        [12, 12, 15, 14, 9, 9, 0, 14, 0, 0, 0],
    ),
    (
        "Tshirt_WhiteLongSleeveTINT",
        [8, 8, 8, 4, 6, 5, 1, 9, 0, 0, 0],
    ),
    ("Tshirt_PoloStripedTINT", [5, 4, 3, 1, 4, 2, 1, 3, 0, 0, 0]),
    (
        "Vest_DefaultTEXTURE_TINT",
        [4, 6, 3, 12, 5, 4, 0, 8, 0, 0, 0],
    ),
    (
        "Shirt_FormalWhite_ShortSleeveTINT",
        [7, 1, 1, 0, 5, 2, 12, 3, 0, 0, 0],
    ),
    ("Shirt_HawaiianTINT", [2, 1, 0, 0, 3, 1, 0, 1, 0, 0, 0]),
    ("Shirt_CropTopNoArmTINT", [4, 5, 3, 5, 4, 2, 0, 4, 0, 0, 0]),
    ("BoobTube", [2, 5, 0, 1, 3, 1, 0, 4, 0, 0, 0]),
    ("Skirt_Knees", [6, 1, 3, 0, 5, 2, 5, 3, 0, 0, 0]),
    ("Skirt_Normal", [5, 1, 2, 0, 4, 2, 3, 2, 0, 0, 0]),
    ("Glasses_Cosmetic_Normal", [1, 3, 2, 0, 2, 1, 7, 0, 0, 0, 0]),
    ("Glasses_Reading", [1, 3, 1, 0, 1, 1, 20, 0, 0, 0, 0]),
    ("Hat_BaseballCap", [3, 2, 8, 8, 4, 7, 0, 0, 0, 0, 0]),
    ("Hat_BaseballCapTINT", [3, 2, 6, 6, 4, 6, 0, 0, 0, 0, 0]),
    ("Hat_BucketHat", [2, 1, 2, 0, 3, 3, 0, 0, 0, 0, 0]),
    ("Hat_GolfHat", [2, 0, 0, 1, 2, 2, 0, 0, 0, 0, 0]),
    ("Hat_Visor_WhiteTINT", [1, 0, 1, 5, 2, 2, 0, 0, 0, 0, 0]),
    ("Hat_Fedora", [1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0]),
    ("Dress_Knees", [4, 0, 0, 0, 4, 1, 0, 0, 0, 0, 0]),
    ("DressKnees_Straps", [3, 0, 0, 0, 4, 1, 0, 0, 0, 0, 0]),
    ("Dress_SmallStrapless", [2, 0, 0, 0, 3, 1, 0, 0, 0, 0, 0]),
    ("Dress_SmallStraps", [2, 0, 0, 0, 3, 1, 0, 0, 0, 0, 0]),
    ("Dress_Long", [3, 0, 0, 0, 3, 1, 0, 0, 0, 0, 0]),
    ("Dress_long_Straps", [1, 0, 0, 0, 2, 1, 0, 0, 0, 0, 0]),
    ("Dress_Normal", [4, 0, 0, 0, 4, 2, 0, 0, 0, 0, 0]),
    ("Dress_Straps", [2, 0, 0, 0, 3, 1, 0, 0, 0, 0, 0]),
    ("Necklace_Crucifix", [1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0]),
    ("Bag_Schoolbag", [1, 0, 6, 1, 1, 2, 0, 0, 0, 0, 0]),
    ("Comb", [0, 4, 0, 3, 0, 1, 2, 0, 0, 0, 14]),
    ("Toothbrush", [0, 0, 0, 2, 0, 1, 0, 0, 0, 0, 22]),
    ("Toothpaste", [0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 18]),
    ("Mirror", [0, 3, 0, 1, 0, 1, 2, 0, 0, 0, 6]),
    ("Razor", [0, 1, 0, 2, 0, 1, 0, 0, 0, 0, 10]),
    ("Sponge", [0, 0, 0, 0, 0, 4, 0, 6, 14, 0, 8]),
    ("BottleOpener", [0, 0, 0, 0, 0, 3, 1, 0, 12, 0, 0]),
    ("Corkscrew", [0, 0, 0, 0, 0, 1, 0, 0, 6, 0, 0]),
    ("Spatula", [0, 0, 0, 0, 0, 2, 0, 0, 18, 0, 0]),
    ("TinOpener", [0, 0, 0, 0, 0, 2, 0, 0, 10, 0, 0]),
];

/// Local SplitMix64 state for one storage slot, independent of global RNGs.
struct Rolls(
    /// Wrapping counter initialized from the world and object address.
    u64,
);

/// Stable integer sampling for loot only.
impl Rolls {
    /// Mixes `seed` with each byte in `address` using a wrapping FNV-1a step.
    fn new(seed: u64, address: impl Iterator<Item = u8>) -> Self {
        Self(address.fold(seed, |state, byte| {
            (state ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        }))
    }

    /// Returns a sample below `limit` using the high half of a 32-bit product.
    ///
    /// All calls use positive bounds. Multiplication fits in 64 bits.
    fn below(&mut self, limit: u32) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let sample = (value ^ (value >> 31)) >> 32;
        (sample * u64::from(limit)) >> 32
    }

    /// Picks one entry from `values`, returning none for an empty or oversized list.
    fn choose<'a, T>(&mut self, values: &'a [T]) -> Option<&'a T> {
        let count = u32::try_from(values.len()).ok().filter(|&n| n > 0)?;
        values.get(usize::try_from(self.below(count)).ok()?)
    }
}

/// Chooses initial short item keys for a single server-defined storage slot.
///
/// The saved world `seed`, XYZ tile `square`, `object` and container `index`,
/// `profile` and [`VERSION`] determine a stable sequence. The profile first
/// sets the chance of an empty container and then the maximum number of
/// draws without replacement. Lower `capacity` truncates the same sequence.
///
/// A zero capacity, invalid world address or negative index yields no items.
/// Refrigerators stay empty until the catalog supports food.
/// See the [module example](crate::loot).
pub fn roll(
    seed: u64,
    square: [i32; 3],
    object: i16,
    index: i16,
    profile: Profile,
    capacity: u8,
) -> Vec<&'static str> {
    let [x, y, z] = square;
    if capacity == 0
        || !(0..65536).contains(&x)
        || !(0..65536).contains(&y)
        || !(-32..=31).contains(&z)
        || object < 0
        || index < 0
    {
        return Vec::new();
    }
    let (column, empty_percent, maximum): (usize, u64, u8) = match profile {
        Profile::Wardrobe => (0, 20, 4),
        Profile::Dresser => (1, 25, 4),
        Profile::SchoolLocker => (2, 35, 3),
        Profile::GymLocker => (3, 30, 3),
        Profile::ClothingStore => (4, 10, 6),
        Profile::Storage => (5, 65, 3),
        Profile::Office => (6, 70, 2),
        Profile::Laundry => (7, 40, 4),
        Profile::Kitchen => (8, 35, 3),
        Profile::Fridge => return Vec::new(),
        Profile::Bathroom => (10, 30, 4),
    };
    let address = [VERSION, profile as u8]
        .into_iter()
        .chain(square.into_iter().flat_map(i32::to_le_bytes))
        .chain(object.to_le_bytes())
        .chain(index.to_le_bytes());
    let mut rolls = Rolls::new(seed, address);
    if rolls.below(100) < empty_percent {
        return Vec::new();
    }
    let draws = 1 + rolls.below(u32::from(maximum));
    let mut weights = ITEMS.map(|(_, row)| row[column]);
    let mut total: u32 = weights.iter().copied().map(u32::from).sum();
    let mut result = Vec::with_capacity(usize::from(maximum.min(capacity)));
    for _ in 0..draws.min(u64::from(capacity)) {
        let mut ticket = rolls.below(total);
        for ((key, _), weight) in ITEMS.iter().zip(&mut weights) {
            if ticket < u64::from(*weight) {
                result.push(*key);
                total -= u32::from(*weight);
                *weight = 0;
                break;
            }
            ticket -= u64::from(*weight);
        }
    }
    result
}

/// Curated items by room, independent of the catalog's persistent ID order.
///
/// Empty profiles retain the original distribution. General storage also has
/// a smaller chance of an item from the entire approved plain-item registry.
fn supplies(profile: Profile) -> &'static [&'static str] {
    match profile {
        Profile::Wardrobe | Profile::Dresser => &["Sheet", "Pillow", "Button", "Needle"],
        Profile::SchoolLocker => &[
            "Eraser",
            "Calculator",
            "Paperclip",
            "MarkerBlack",
            "Crayons",
            "RubberBand",
        ],
        Profile::GymLocker => &[
            "TennisBall",
            "Baseball",
            "Football",
            "Basketball",
            "GolfBall",
            "Bandaid",
        ],
        Profile::Storage => &[
            "Rope",
            "String",
            "Nails",
            "Screws",
            "NailsBox",
            "ScrewsBox",
            "NutsBolts",
            "Hinge",
            "Saw",
            "Pliers",
            "MeasuringTape",
            "Paintbrush",
            "Sheet",
            "Tarp",
            "ScrapMetal",
            "Needle",
            "LightBulb",
            "ElectricWire",
            "RippedSheets",
        ],
        Profile::Office => &[
            "Paperclip",
            "PaperclipBox",
            "Clipboard",
            "Eraser",
            "Calculator",
            "MarkerBlack",
            "MarkerBlue",
            "MarkerRed",
            "Stapler",
            "HolePuncher",
            "RubberBand",
            "Scotchtape",
        ],
        Profile::Laundry => &[
            "Sheet",
            "SheetRope",
            "Pillow",
            "RippedSheets",
            "DenimStrips",
            "DryerLint",
            "Button",
            "Needle",
            "String",
            "Thimble",
        ],
        Profile::Kitchen => &[
            "Plate",
            "BakingPan",
            "BakingTray",
            "MuffinTray",
            "KitchenTongs",
            "OvenMitt",
            "Whisk",
            "CheeseGrater",
            "Ladle",
            "Strainer",
            "WoodenSpoon",
            "JarLid",
        ],
        Profile::Bathroom => &[
            "Bandage",
            "Bandaid",
            "Tweezers",
            "CottonBalls",
            "Coldpack",
            "ToiletBrush",
        ],
        Profile::ClothingStore | Profile::Fridge => &[],
    }
}

/// Returns an optional disabled clock's hour and minute for a fresh dresser.
///
/// The `seed`, tile `square`, `object`, slot `index` and `profile` identify
/// the same address as [`roll`]. This independent stream leaves the original
/// clothing and supplies unchanged. The caller still checks available space.
///
/// # Examples
///
/// ```
/// use world::loot::{Profile, alarm_clock};
/// assert_eq!(alarm_clock(1, [12, 35, 0], 1, 0, Profile::Fridge), None);
/// ```
pub fn alarm_clock(
    seed: u64,
    square: [i32; 3],
    object: i16,
    index: i16,
    profile: Profile,
) -> Option<(i32, i32)> {
    if profile != Profile::Dresser {
        return None;
    }
    let address = [b'A', 1, profile as u8]
        .into_iter()
        .chain(square.into_iter().flat_map(i32::to_le_bytes))
        .chain(object.to_le_bytes())
        .chain(index.to_le_bytes());
    let mut rolls = Rolls::new(seed, address);
    if rolls.below(8) != 0 {
        return None;
    }
    Some((
        i32::try_from(rolls.below(23)).ok()?,
        i32::try_from(rolls.below(6)).ok()? * 10,
    ))
}

/// Returns a flashlight key for some new general storage slots.
///
/// The `seed`, tile `square`, `object`, `index` and `profile` identify the
/// same slot as [`alarm_clock`]. The caller checks capacity before insertion.
///
/// # Examples
///
/// ```
/// use world::loot::{Profile, flashlight};
/// assert_eq!(flashlight(1, [12, 35, 0], 1, 0, Profile::Fridge), None);
/// ```
pub fn flashlight(
    seed: u64,
    square: [i32; 3],
    object: i16,
    index: i16,
    profile: Profile,
) -> Option<&'static str> {
    if profile != Profile::Storage {
        return None;
    }
    let address = [b'L', 1, profile as u8]
        .into_iter()
        .chain(square.into_iter().flat_map(i32::to_le_bytes))
        .chain(object.to_le_bytes())
        .chain(index.to_le_bytes());
    match Rolls::new(seed, address).below(16) {
        0 => Some("HandTorch"),
        1 => Some("Torch"),
        _ => None,
    }
}

/// Selects an optional construction bundle for previously unopened storage.
///
/// The world `seed`, tile `square`, `object`, `index` and approved `profile`
/// identify the slot as in [flashlight]. The result gives the individual
/// short keys in insertion order and their total weight in thousandths.
/// The caller checks both limits before making any reservations.
///
/// # Examples
///
/// ```
/// use world::loot::{Profile, construction};
/// assert_eq!(construction(1, [12, 35, 0], 1, 0, Profile::Dresser), None);
/// ```
pub fn construction(
    seed: u64,
    square: [i32; 3],
    object: i16,
    index: i16,
    profile: Profile,
) -> Option<(&'static [&'static str], u16)> {
    if profile != Profile::Storage {
        return None;
    }
    let address = [b'B', 1, profile as u8]
        .into_iter()
        .chain(square.into_iter().flat_map(i32::to_le_bytes))
        .chain(object.to_le_bytes())
        .chain(index.to_le_bytes());
    match Rolls::new(seed, address).below(32) {
        0..=5 => Some((
            &["Plank", "Plank", "Nails", "Nails", "Nails", "Nails"],
            6200,
        )),
        6..=8 => Some((&["Hammer"], 1500)),
        9..=10 => Some((&["Crowbar"], 2000)),
        11 => Some((&["Sledgehammer"], 6000)),
        12 => Some((&["Sledgehammer2"], 6000)),
        _ => None,
    }
}

/// Rolls initial loot and substitutes at most one supply without adding slots.
///
/// The inputs `seed`, `square`, `object`, `index`, `profile` and `capacity`
/// have the same meaning as in [`roll`]. The server supplies a complete
/// `catalog` of approved short keys after the original 55 types, sorted
/// by short key. Missing or unsupported supplies leave the draw unchanged.
/// A separate stream decides whether to replace the first draw. Truncating
/// capacity therefore cannot change an earlier selection.
///
/// # Examples
///
/// ```
/// use world::loot::{Profile, roll_with_supplies};
/// let materials = ["Rope", "Sheet"];
/// let items = roll_with_supplies(1, [12, 35, 0], 1, 0, Profile::Storage, 2, &materials);
/// assert!(items.len() <= 2);
/// ```
pub fn roll_with_supplies(
    seed: u64,
    square: [i32; 3],
    object: i16,
    index: i16,
    profile: Profile,
    capacity: u8,
    catalog: &[impl AsRef<str>],
) -> Vec<&str> {
    let mut items: Vec<&str> = roll(seed, square, object, index, profile, capacity);
    let pool = supplies(profile);
    if items.is_empty() || catalog.is_empty() || pool.is_empty() {
        return items;
    }
    let address = [b'S', SUPPLIES_VERSION, profile as u8]
        .into_iter()
        .chain(square.into_iter().flat_map(i32::to_le_bytes))
        .chain(object.to_le_bytes())
        .chain(index.to_le_bytes());
    let mut rolls = Rolls::new(seed, address);
    let chance = match profile {
        Profile::Wardrobe | Profile::Dresser => 15,
        Profile::Office | Profile::Storage | Profile::Laundry => 65,
        _ => 40,
    };
    if rolls.below(100) < chance {
        let selection = if profile == Profile::Storage && rolls.below(4) == 0 {
            rolls.choose(catalog).map(AsRef::as_ref)
        } else {
            rolls.choose(pool).and_then(|&key| {
                catalog
                    .binary_search_by(|entry| entry.as_ref().cmp(key))
                    .ok()
                    .and_then(|index| catalog.get(index))
                    .map(AsRef::as_ref)
            })
        };
        if let (Some(first), Some(key)) = (items.first_mut(), selection) {
            *first = key;
        }
    }
    items
}

#[cfg(test)]
#[path = "../tests/unit/loot.rs"]
mod tests;
