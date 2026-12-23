//! Ruzoid's append-only item identifiers for Build 42.23.0.
use protocol::character::{Benefits, Definitions, HOUSEHOLD_ITEMS};

/// Container type reserved for inventories and unavailable as an editor garment.
const SCHOOLBAG: &str = "Bag_Schoolbag";

/// Emits starter types in permanent ID order by expanding garment families.
///
/// Each group supplies a body slot, the fixed part of the type and the
/// supported variant suffixes. Keep these original 44 indices fixed.
/// The generic furniture script follows household items in [`world_dictionary`].
fn variants() -> impl Iterator<Item = (String, &'static str)> {
    let groups: &[(&str, &str, &[&str])] = &[
        ("belt", "Belt", &["2"]),
        ("tshirt", "Tshirt_", &["PoloTINT"]),
        ("socks", "Socks_", &["Long"]),
        ("shoes", "Shoes_", &["TrainerTINT"]),
        ("longskirt", "Skirt_", &["Long"]),
        ("tanktop", "Shirt_", &["CropTopTINT"]),
        ("shirt", "Shirt_", &["FormalTINT"]),
        ("socks", "Socks_", &["Ankle"]),
        ("shoes", "Shoes_", &["Strapped"]),
        ("skirt", "Skirt_", &["Mini"]),
        ("pants", "Trousers_", &["Denim"]),
        ("pants_skinny", "Trousers_", &["DefaultTEXTURE_TINT"]),
        ("shortpants", "Shorts_", &["LongDenim"]),
        ("shortsshort", "Shorts_Short", &["Denim", "Formal"]),
        ("shoes", "Shoes_", &["Random"]),
        (
            "tshirt",
            "Tshirt_",
            &[
                "DefaultTEXTURE_TINT",
                "WhiteLongSleeveTINT",
                "PoloStripedTINT",
            ],
        ),
        ("tanktop", "Vest_", &["DefaultTEXTURE_TINT"]),
        (
            "shortsleeveshirt",
            "Shirt_",
            &["FormalWhite_ShortSleeveTINT", "HawaiianTINT"],
        ),
        ("tanktop", "Shirt_", &["CropTopNoArmTINT"]),
        ("underweartop", "", &["BoobTube"]),
        ("skirt", "Skirt_", &["Knees"]),
        ("longskirt", "Skirt_", &["Normal"]),
        ("eyes", "Glasses_", &["Cosmetic_Normal", "Reading"]),
        (
            "hat",
            "Hat_",
            &[
                "BaseballCap",
                "BaseballCapTINT",
                "BucketHat",
                "GolfHat",
                "Fedora",
                "Visor_WhiteTINT",
            ],
        ),
        (
            "dress",
            "Dress",
            &["_Knees", "Knees_Straps", "_SmallStrapless", "_SmallStraps"],
        ),
        (
            "longdress",
            "Dress_",
            &["Long", "long_Straps", "Normal", "Straps"],
        ),
        ("necklace", "Necklace_", &["Crucifix"]),
        ("back", "", &[SCHOOLBAG]),
    ];
    groups.iter().flat_map(|&(slot, prefix, variants)| {
        variants
            .iter()
            .map(move |suffix| (format!("{prefix}{suffix}"), slot))
    })
}

/// Returns the ordered dictionary names and matching server-side equipment rules.
///
/// Only the unemployed profession without selected traits is enabled.
///
/// # Errors
///
/// Rejects a duplicate short name or a dictionary ID outside the signed short range.
pub(crate) fn starter() -> anyhow::Result<(Vec<String>, Definitions)> {
    let mut defs = Definitions::default();
    defs.professions
        .insert("base:unemployed".to_owned(), Benefits::default());
    let mut names = Vec::new();
    for (name, slot) in variants() {
        let asset = match name.as_str() {
            "Belt2" => "Belt",
            SCHOOLBAG => "Bag_SchoolBag",
            "BoobTube" => "Shirt_BoobTube",
            other => other,
        };
        let entry = (
            i16::try_from(names.len())?,
            asset.to_owned(),
            format!("base:{slot}"),
        );
        anyhow::ensure!(
            defs.clothing.insert(name.to_owned(), entry).is_none(),
            "duplicate starter item"
        );
        names.push(name);
    }
    Ok((names, defs))
}

/// Returns the loot dictionary and matching metadata in persistent ID order.
///
/// Household items have no clothing asset or body location and cannot be
/// granted by the character editor.
///
/// # Errors
///
/// Rejects duplicate type names and indices outside the signed short range.
pub(crate) fn dictionary() -> anyhow::Result<(Vec<String>, Definitions)> {
    let (mut names, mut defs) = starter()?;
    for &(key, _) in HOUSEHOLD_ITEMS {
        let entry = (i16::try_from(names.len())?, String::new(), String::new());
        anyhow::ensure!(
            defs.clothing.insert(key.to_owned(), entry).is_none(),
            "duplicate household item"
        );
        names.push(key.to_owned());
    }
    Ok((names, defs))
}

/// Appends the generic furniture script to the loot dictionary for world use.
///
/// The script occupies persistent index 54. Its sprite comes from an authorized
/// pickup. Neither the character editor nor ordinary loot can choose one.
///
/// # Errors
///
/// Rejects invalid loot definitions, an index shift or a duplicate script.
pub(crate) fn world_dictionary() -> anyhow::Result<(Vec<String>, Definitions)> {
    let (mut names, mut defs) = dictionary()?;
    let registry = i16::try_from(names.len())?;
    anyhow::ensure!(registry == 54, "unexpected Moveable dictionary index");
    let entry = (registry, String::new(), String::new());
    anyhow::ensure!(
        defs.clothing.insert("Moveable".to_owned(), entry).is_none(),
        "duplicate furniture script"
    );
    names.push("Moveable".to_owned());
    Ok((names, defs))
}

#[cfg(test)]
#[path = "../tests/unit/wardrobe.rs"]
mod tests;
