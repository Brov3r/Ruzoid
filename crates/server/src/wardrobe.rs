//! Ruzoid's append-only starter item identifiers for Build 42.23.0.
use protocol::character::{Benefits, Definitions};

/// Container type reserved for inventories and unavailable as an editor garment.
const SCHOOLBAG: &str = "Bag_Schoolbag";

/// Emits starter types in permanent ID order by expanding garment families.
///
/// Each group supplies a body slot, the fixed part of the type and the
/// supported variant suffixes. Append new groups at the end so existing
/// item IDs keep their meaning in saved inventories.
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

#[cfg(test)]
#[path = "../tests/unit/wardrobe.rs"]
mod tests;
