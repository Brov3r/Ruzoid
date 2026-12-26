//! Ruzoid's append-only item identifiers for Build 42.23.0.
use anyhow::{Context, ensure};
use protocol::character::{Benefits, Definitions, HOUSEHOLD_ITEMS};
use rusqlite::Connection;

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

/// Projects the verified Build 42.23.0 ComboItem subset into `definitions`.
///
/// The immutable `catalog` supplies indices, weights and full condition. The
/// first 55 indices already have dedicated editor, household or carton rules.
/// The offline generator only marks records without callbacks, variable
/// models, component state or other unsupported saved fields.
///
/// # Errors
///
/// Fails startup on a malformed key, an unsupported precision, an ambiguous
/// index, a missing entry or a database error. Discard partial definitions.
pub(crate) fn load_plain(
    catalog: &Connection,
    definitions: &mut Definitions,
) -> anyhow::Result<()> {
    let mut statement = catalog.prepare(
        "SELECT substr(name,6), id, properties->>'plainWeightMilli',
                abs((properties->>'Weight')*1000 - (properties->>'plainWeightMilli')) < 0.000001,
                coalesce(properties->>'ConditionMax', 10)
         FROM catalog
         WHERE kind='item' AND id>=55 AND name GLOB 'Base.*'
           AND properties->>'ItemType'='base:normal'
           AND properties->>'plainWeightMilli' BETWEEN 1 AND 15000
         ORDER BY name",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        ensure!(
            row.get::<_, bool>(3)?,
            "unsupported weight precision for {key}"
        );
        definitions
            .register_plain_with_condition(&key, row.get(1)?, row.get(2)?, row.get(4)?)
            .with_context(|| format!("invalid plain item {key}"))?;
    }
    let count = definitions.plain.keys().len();
    ensure!(
        count == 543,
        "unexpected Build 42.23.0 plain item count {count}"
    );
    // The alarm's version-253 suffix cannot use the plain supply record.
    let alarm: i16 = catalog.query_row(
        "SELECT id FROM catalog WHERE kind='item' AND name='Base.AlarmClock2'
           AND properties->>'ItemType'='base:alarmclock' AND properties->>'Weight'=1
           AND properties->>'plainWeightMilli' IS NULL",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        alarm == 77
            && !definitions.clothing.values().any(|entry| entry.0 == alarm)
            && definitions
                .clothing
                .insert("AlarmClock2".into(), (alarm, String::new(), String::new()))
                .is_none(),
        "invalid AlarmClock2 registration"
    );
    for (key, expected, weight, delta) in [
        ("HandTorch", 1927_i16, 0.5, 0.006),
        ("Torch", 4535_i16, 1.0, 0.007),
    ] {
        let id: i16 = catalog.query_row(
            "SELECT id FROM catalog WHERE kind='item' AND name='Base.' || ?1
               AND properties->>'ItemType'='base:drainable'
               AND properties->>'Weight'=?2 AND properties->>'UseDelta'=?3
               AND properties->>'ActivatedItem'=1 AND properties->>'KeepOnDeplete'=1
               AND properties->>'DisappearOnUse'=0 AND properties->>'ReplaceOnDeplete' IS NULL
               AND coalesce(properties->>'UseWhileEquipped',1)=1
               AND coalesce(properties->>'UseWhileUnequipped',0)=0
               AND properties->>'plainWeightMilli' IS NULL",
            rusqlite::params![key, weight, delta],
            |row| row.get(0),
        )?;
        ensure!(
            id == expected
                && !definitions.clothing.values().any(|entry| entry.0 == id)
                && definitions
                    .clothing
                    .insert(key.into(), (id, String::new(), String::new()))
                    .is_none(),
            "invalid light registration for {key}"
        );
    }
    load_tools(catalog, definitions)?;
    // BloodClothingType sums each configured group, including inherited parts.
    // Only the five groups present on pristine starter cotton are reviewed.
    let mut cotton = catalog.prepare(
        "SELECT id, substr(name,6),
             (SELECT sum(CASE value
                 WHEN 'ShirtNoSleeves' THEN 3 WHEN 'Shirt' THEN 5
                 WHEN 'ShirtLongSleeves' THEN 7 WHEN 'ShortsShort' THEN 3
                 WHEN 'Trousers' THEN 5 ELSE -100 END)
              FROM json_each(properties, '$.BloodLocation'))
         FROM catalog
         WHERE kind='item' AND id<43
           AND properties->>'ItemType'='base:clothing'
           AND properties->>'FabricType'='Cotton'
           AND EXISTS (SELECT 1 FROM json_each(properties, '$.Tags')
                       WHERE value='base:ripclothingcotton')
           AND NOT EXISTS (SELECT 1 FROM json_each(properties, '$.Tags')
                           WHERE value='base:buckle')",
    )?;
    let mut garments = cotton.query([])?;
    while let Some(row) = garments.next()? {
        let id = row.get(0)?;
        let key: String = row.get(1)?;
        let parts: u8 = row.get(2)?;
        ensure!(
            (2..=10).contains(&parts)
                && definitions
                    .clothing
                    .get(&key)
                    .is_some_and(|entry| entry.0 == id)
                && definitions.cotton_parts.insert(id, parts).is_none(),
            "invalid cotton garment {key}"
        );
    }
    ensure!(
        definitions.cotton_parts.len() == 25,
        "unexpected cotton garment count"
    );
    Ok(())
}

/// Admits the exact five version-253 construction weapons to `definitions`.
///
/// The immutable `catalog` supplies item IDs, weight, tool attributes and
/// hand requirements. No construction item can double as an editor garment.
///
/// # Errors
///
/// Rejects a missing script, changed weapon properties, ambiguous IDs and malformed rows.
/// Discard partially populated definitions on failure.
fn load_tools(catalog: &Connection, definitions: &mut Definitions) -> anyhow::Result<()> {
    let mut statement = catalog.prepare(
        "SELECT id FROM catalog WHERE kind='item' AND name='Base.' || ?1
           AND properties->>'ItemType'='base:weapon'
           AND properties->>'plainWeightMilli' IS NULL
           AND properties->>'Weight'=?2 AND properties->>'ConditionMax'=?3
           AND coalesce(properties->>'HeadCondition',0)=?4
           AND coalesce(properties->>'TwoHandWeapon',0)=?5
           AND coalesce(properties->>'RequiresEquippedBothHands',0)=?6
           AND properties->>'MaxRange'=?7 AND properties->>'MinDamage'=?8
           AND properties->>'MaxDamage'=?9 AND properties->>'MinAngle'=?10
           AND properties->>'MinSightRange' IS NULL AND properties->>'MaxSightRange' IS NULL
           AND properties->>'FireMode' IS NULL AND properties->>'ClipSize' IS NULL
           AND properties->>'LuaCreate' IS NULL AND properties->>'HeadConditionMax' IS NULL",
    )?;
    for (key, weight, condition, head, two, both, [range, min, max, angle]) in [
        ("Hammer", 1.5, 10, 10, false, false, [1.1, 0.5, 1.0, 0.67]),
        ("Crowbar", 2.0, 15, 0, true, false, [1.25, 0.6, 1.15, 0.75]),
        ("Plank", 3.0, 10, 0, true, false, [1.3, 0.4, 0.6, 0.75]),
        (
            "Sledgehammer",
            6.0,
            10,
            10,
            true,
            true,
            [1.35, 2.0, 3.0, 0.8],
        ),
        (
            "Sledgehammer2",
            6.0,
            10,
            10,
            true,
            true,
            [1.35, 2.0, 3.0, 0.8],
        ),
    ] {
        let id: i16 = statement
            .query_row(
                rusqlite::params![
                    key, weight, condition, head, two, both, range, min, max, angle
                ],
                |row| row.get(0),
            )
            .with_context(|| format!("unsupported construction tool {key}"))?;
        ensure!(
            id >= 0
                && !definitions.clothing.values().any(|entry| entry.0 == id)
                && definitions
                    .clothing
                    .insert(key.into(), (id, String::new(), String::new()))
                    .is_none(),
            "invalid construction tool registration for {key}"
        );
        protocol::character::Clothing::loot(protocol::equipment::ItemId(1), key, definitions)
            .with_context(|| format!("ambiguous construction tool identity for {key}"))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/wardrobe.rs"]
mod tests;
