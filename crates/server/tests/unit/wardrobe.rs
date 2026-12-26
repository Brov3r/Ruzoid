//! Stable Ruzoid dictionary IDs and authorized starting gear.
use super::starter;
use protocol::{character::initial, create::CreatePlayer};

/// Checks every approved supply against the actual admission dictionary.
///
/// # Errors
///
/// Propagates any invalid item record or failed character restoration.
///
/// # Panics
///
/// Fails if a type changes ID, gains a worn location or enters the wrong family.
#[test]
fn catalog_plain_records() -> anyhow::Result<()> {
    use protocol::{
        character::{Clothing, Inventory},
        equipment::ItemId,
    };
    let registry = crate::test_registry::registry();
    let definitions = &registry.definitions;
    let dictionary = registry.dictionary();
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    request.worn.clear();
    let save = initial(&request, [1200.5, 3400.5, 0.0], definitions)?;
    let mut inventory = Inventory::from_character(&save, definitions)?;
    assert_eq!(definitions.plain.keys().len(), 543);
    for (number, key) in (1..).zip(definitions.plain.keys()) {
        let id = ItemId(number);
        let item = Clothing::loot(id, key, definitions)?;
        let index = usize::try_from(item.item().registry)?;
        assert!(index >= 55);
        assert_eq!(&dictionary.items[index], key);
        assert_eq!(item.record().len(), 16);
        assert!(item.garment().location.is_empty());
        inventory.insert(item.clone())?;
        assert!(!inventory.can_wear(id));
        let mut restored = Inventory::from_character(&inventory.to_character()?, definitions)?;
        assert_eq!(restored.take(id)?.record(), item.record());
        inventory = restored;
    }
    assert_eq!(inventory.to_character()?, save);
    for key in [
        "Axe",
        "WaterBottle",
        "DuctTape",
        "Apple",
        "CreditCard",
        "BathTowelWet",
        "Yarn",
    ] {
        assert!(Clothing::loot(ItemId(100), key, definitions).is_err());
    }
    Ok(())
}

/// Verifies permanent indices and the absence of body slots for plain loot.
///
/// # Errors
///
/// Propagates an incompatible dictionary, item record or fixture.
///
/// # Panics
///
/// Fails if a starter index moves or if an editor request can mint household loot.
#[test]
fn household_dictionary() -> anyhow::Result<()> {
    let (names, defs) = super::dictionary()?;
    let (original, _) = starter()?;
    assert_eq!(names[..44], original);
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    for (offset, key) in [
        "Comb",
        "Toothbrush",
        "Toothpaste",
        "Mirror",
        "Razor",
        "Sponge",
        "BottleOpener",
        "Corkscrew",
        "Spatula",
        "TinOpener",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(names[44 + offset], key);
        let item = protocol::character::Clothing::loot(protocol::equipment::ItemId(1), key, &defs)?;
        assert_eq!(usize::try_from(item.item().registry)?, 44 + offset);
        assert!(item.garment().location.is_empty());
        request.worn[0].kind = key;
        assert!(initial(&request, [100.0, 100.0, 0.0], &defs).is_err());
    }
    Ok(())
}

/// The captured outfit retains its original Ruzoid IDs across catalog growth.
///
/// # Errors
///
/// Propagates an invalid catalog, malformed anonymized input or save failure.
///
/// # Panics
///
/// Fails on an incompatible ID, asset, canonical location or profession.
#[test]
fn captured_outfit_uses_local_ids() -> anyhow::Result<()> {
    let (names, defs) = starter()?;
    let request = CreatePlayer::decode(include_bytes!(
        "../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    assert_eq!(names.len(), defs.clothing.len());
    for (index, item) in request.worn.iter().enumerate() {
        assert_eq!(names[index], item.kind);
        assert_eq!(defs.clothing[item.kind].0, i16::try_from(index)?);
    }
    assert_eq!(defs.clothing["Belt2"].1, "Belt");
    assert_eq!(defs.clothing["Skirt_Long"].2, "base:longskirt");
    assert_eq!(defs.professions.len(), 1);
    assert!(defs.traits.is_empty());
    let saved = initial(&request, [100.5, 200.5, 1.0], &defs)?;
    // The first inventory record follows the sanitized descriptor, visual
    // and item container header. It must reference the local belt ID.
    assert_eq!(&saved[239..241], &0i16.to_be_bytes());
    Ok(())
}

/// The second editor outfit resolves to distinct body locations.
///
/// # Errors
///
/// Propagates registration or ID conversion failures.
///
/// # Panics
///
/// Fails if a garment is missing, aliases an occupied slot or resolves to the wrong type.
#[test]
fn alternate_editor_outfit() -> anyhow::Result<()> {
    let (names, defs) = starter()?;
    let mut locations = std::collections::HashSet::new();
    for item in [
        "Belt2",
        "Shirt_CropTopTINT",
        "Shirt_FormalTINT",
        "Socks_Ankle",
        "Shoes_Strapped",
        "Skirt_Mini",
    ] {
        let (id, _, location) = &defs.clothing[item];
        assert_eq!(names[usize::try_from(*id)?], item);
        assert!(locations.insert(location));
    }
    assert!(!defs.clothing.contains_key("KeyRing"));
    Ok(())
}

/// Every generated variant maps to its own type, asset and canonical body slot.
///
/// # Errors
///
/// Propagates invalid definitions or ID conversion failures.
///
/// # Panics
///
/// Fails on a missing family variant or a changed ID from the first autonomous saves.
#[test]
fn generated_variants() -> anyhow::Result<()> {
    let (items, definitions) = starter()?;
    for (index, kind) in items.iter().enumerate() {
        let (id, asset, location) = &definitions.clothing[kind];
        assert_eq!(usize::try_from(*id)?, index);
        assert!(location.starts_with("base:"));
        assert!(!asset.is_empty());
    }
    for (id, kind, location) in [
        (16, "Tshirt_DefaultTEXTURE_TINT", "base:tshirt"),
        (18, "Tshirt_PoloStripedTINT", "base:tshirt"),
        (28, "Hat_BaseballCap", "base:hat"),
        (29, "Hat_BaseballCapTINT", "base:hat"),
        (41, "Dress_Straps", "base:longdress"),
        (42, "Necklace_Crucifix", "base:necklace"),
        (43, "Bag_Schoolbag", "base:back"),
    ] {
        assert_eq!(items[id], kind);
        assert_eq!(definitions.clothing[kind].2, location);
    }
    assert_eq!(definitions.clothing["Bag_Schoolbag"].1, "Bag_SchoolBag");
    Ok(())
}
