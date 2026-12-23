//! Server-generated loot checked against independent, sanitized record boundaries.
//!
//! Combining two reference slices is a synthetic operation and contributes no
//! additional packet coverage.

use protocol::{
    character::{Benefits, Clothing, Definitions, Inventory, initial},
    create::CreatePlayer,
    equipment::{Container, Group, ItemId, Packet},
    login::Error,
};

/// Checks a generated belt in the single-group object response from N7794.
///
/// # Errors
///
/// Propagates rejected dictionary entries or addition encoding failures.
///
/// # Panics
///
/// Fails if the target differs from N7794 or the garment differs from A672
/// outside the assigned ID and server-selected tint.
#[test]
fn pristine_belt_in_object_group() -> Result<(), Box<dyn std::error::Error>> {
    let mut defs = Definitions::default();
    defs.clothing
        .insert("Belt2".into(), (2463, "Belt".into(), "base:belt".into()));
    let belt = Clothing::loot(ItemId(700), "Belt2", &defs)?;
    let addition = Packet::Add {
        target: Container::Object {
            square: [1200, 3400, 0],
            object: 2,
            index: 0,
        },
        groups: vec![Group {
            item: belt.item(),
            second: None,
        }],
    }
    .encode()?;
    let mut group = *include_bytes!("fixtures/created-belt.bin");
    group[11..15].copy_from_slice(&700_i32.to_be_bytes());
    group[37..40].fill(255);
    assert_eq!(
        &addition[..19],
        &include_bytes!("fixtures/equipment/add-world.bin")[..19]
    );
    assert_eq!(&addition[19..], &group);
    assert_eq!(belt.garment().location, "base:belt");
    Ok(())
}

/// Checks independent loot IDs and an unworn hat inside a generated bag.
///
/// # Errors
///
/// Propagates incompatible fixtures, transfers or saved records.
///
/// # Panics
///
/// Fails on unwanted equipment, new contents, changed appearance or lost identity.
#[test]
fn schoolbag_and_hat() -> Result<(), Error> {
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    request.worn.clear();
    let mut defs = Definitions::default();
    defs.professions
        .insert(request.profession.into(), Benefits::default());
    defs.clothing.insert(
        "Hat_BaseballCap".into(),
        (28, "Hat_BaseballCap".into(), "base:hat".into()),
    );
    defs.clothing.insert(
        "Bag_Schoolbag".into(),
        (43, "Bag_SchoolBag".into(), "base:back".into()),
    );
    let save = initial(&request, [1200.5, 3400.5, 0.0], &defs)?;
    let mut owner = Inventory::from_character(&save, &defs)?;
    let bag = Clothing::loot(ItemId(701), "Bag_Schoolbag", &defs)?;
    assert!(bag.is_bag());
    assert_eq!(bag.ids().collect::<Vec<_>>(), [ItemId(701)]);
    let hat = Clothing::loot(ItemId(702), "Hat_BaseballCap", &defs)?;
    assert_eq!(hat.garment().kind, "Base.Hat_BaseballCap");
    assert_eq!((hat.garment().base, hat.garment().texture), (-1, -1));
    owner.insert(bag)?;
    owner.insert_into_bag(ItemId(701), hat)?;
    let restored = Inventory::from_character(&owner.to_character()?, &defs)?;
    assert_eq!(
        restored.ids().collect::<Vec<_>>(),
        [ItemId(701), ItemId(702)]
    );
    assert_eq!(restored.worn_items().count(), 0);
    assert_eq!(restored.hand_ids(), [None, None]);
    Ok(())
}

/// Rejects invalid loot identities and malformed or missing dictionary entries.
///
/// # Panics
///
/// Fails if a bad key or unsupported record can enter a loot table.
#[test]
fn reject_invalid_loot() {
    let mut defs = Definitions::default();
    defs.clothing
        .insert("Belt2".into(), (0, "Belt".into(), "base:belt".into()));
    for id in [-1, 0] {
        assert!(Clothing::loot(ItemId(id), "Belt2", &defs).is_err());
    }
    assert!(Clothing::loot(ItemId(1), "Unknown", &defs).is_err());
    for (name, registry, asset, location) in [
        ("Base.Belt2", 0, "Belt", "base:belt"),
        ("Belt2", -1, "Belt", "base:belt"),
        ("Belt2", 0, "", "base:belt"),
        ("Belt2", 0, "Belt", ""),
        ("Bag_Schoolbag", 43, "Bag_Schoolbag", "base:back"),
    ] {
        defs.clothing
            .insert(name.into(), (registry, asset.into(), location.into()));
        assert!(Clothing::loot(ItemId(1), name, &defs).is_err());
    }
}
