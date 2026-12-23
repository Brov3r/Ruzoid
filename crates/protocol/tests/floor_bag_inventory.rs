//! Atomic changes to independent character and floor records.
//!
//! The starting belt comes from the sanitized editor request. All bag
//! contents and transfers are synthetic and provide no wire coverage.

use protocol::{
    character::{Benefits, Clothing, Definitions, Inventory, initial},
    create::CreatePlayer,
    equipment::{Hand, ItemId},
    login::Error,
};

/// Returns a character wearing only a belt, its dictionary and the belt ID.
///
/// # Errors
///
/// Propagates an incompatible editor request, garment or character save.
///
/// # Panics
///
/// Fails if the fixture no longer supplies the belt as its first item.
fn player() -> Result<(Inventory, Definitions, ItemId), Error> {
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    request.worn.truncate(1);
    let mut defs = Definitions::default();
    defs.professions
        .insert(request.profession.into(), Benefits::default());
    defs.clothing.insert(
        "Belt2".into(),
        (0, "Belt".into(), request.worn[0].location.into()),
    );
    defs.clothing.insert(
        "Bag_Schoolbag".into(),
        (43, "Bag_SchoolBag".into(), "base:back".into()),
    );
    let save = initial(&request, [1200.5, 3400.5, 0.0], &defs)?;
    let inventory = Inventory::from_character(&save, &defs)?;
    let belt = inventory.items()[0].id();
    Ok((inventory, defs, belt))
}

/// Checks a complete subtree across separate floor and character reloads.
///
/// # Errors
///
/// Propagates rejected transfers or unreadable records.
///
/// # Panics
///
/// Fails if a descendant, a hand reference or the floor identity changes.
#[test]
fn nested_round_trip() -> Result<(), Error> {
    let (mut owner, defs, belt) = player()?;
    let (outer, inner, held) = (ItemId(10), ItemId(11), ItemId(12));
    let mut floor = Clothing::schoolbag(outer, &defs)?;
    for id in [inner, held] {
        owner.insert(Clothing::schoolbag(id, &defs)?)?;
    }
    owner.equip(held, Hand::Both)?;
    owner.set_worn(belt, false)?;
    owner.move_to_bag(inner, belt)?;
    let nested = owner.get(inner).unwrap().record().to_vec();
    let empty = floor.record().to_vec();
    assert_eq!(owner.deposit_on_ground(&mut floor, belt), Err(Error::Index));
    owner.deposit_on_ground(&mut floor, inner)?;
    let saved = owner.to_character()?;
    let packed = floor.record().to_vec();
    let mut owner = Inventory::from_character(&saved, &defs)?;
    let mut floor = Clothing::from_record(&packed, &defs)?;
    assert_eq!(floor.ids().collect::<Vec<_>>(), [outer, inner, belt]);
    assert_eq!(owner.ids().collect::<Vec<_>>(), [held]);
    assert_eq!(owner.hand_ids(), [Some(held); 2]);
    assert_eq!(
        owner.deposit_on_ground(&mut floor, inner),
        Err(Error::Index)
    );
    assert_eq!(
        owner.withdraw_from_ground(&mut floor, belt),
        Err(Error::Index)
    );
    assert_eq!(owner.to_character()?, saved);
    assert_eq!(floor.record(), packed);
    owner.withdraw_from_ground(&mut floor, inner)?;
    assert_eq!(floor.record(), empty);
    assert_eq!(owner.get(inner).unwrap().record(), nested);
    assert!(!owner.worn(inner));
    let restored = Inventory::from_character(&owner.to_character()?, &defs)?;
    assert_eq!(restored.hand_ids(), [Some(held); 2]);
    assert_eq!(restored.ids().collect::<Vec<_>>(), [held, inner, belt]);
    assert!(owner.withdraw_from_ground(&mut floor, inner).is_err());
    Ok(())
}

/// Refuses worn or held sources, non-containers and equipped floor records.
///
/// # Errors
///
/// Propagates setup or serialization failures.
///
/// # Panics
///
/// Fails on an unauthorized change to either owner's serialized state.
#[test]
fn equipment_and_endpoint_validation() -> Result<(), Error> {
    let (mut owner, defs, belt) = player()?;
    let mut floor = Clothing::schoolbag(ItemId(10), &defs)?;
    let empty = floor.record().to_vec();
    let worn = owner.to_character()?;
    assert_eq!(owner.deposit_on_ground(&mut floor, belt), Err(Error::Field));
    assert_eq!(owner.to_character()?, worn);
    owner.equip(belt, Hand::Secondary)?;
    let held = owner.to_character()?;
    assert_eq!(owner.deposit_on_ground(&mut floor, belt), Err(Error::Field));
    assert_eq!(owner.to_character()?, held);
    assert_eq!(floor.record(), empty);
    owner.clear_hands(belt)?;
    owner.deposit_on_ground(&mut floor, belt)?;
    owner.withdraw_from_ground(&mut floor, belt)?;
    assert!(!owner.worn(belt) && !owner.held(belt));
    let mut other = owner.clone();
    let mut garment = owner.take(belt)?;
    owner.insert(floor)?;
    owner.set_worn(ItemId(10), true)?;
    let mut worn_bag = owner.get(ItemId(10)).unwrap().clone();
    let before = other.to_character()?;
    assert!(other.deposit_on_ground(&mut worn_bag, belt).is_err());
    assert_eq!(other.to_character()?, before);
    assert_eq!(worn_bag.record(), empty);
    owner.set_worn(ItemId(10), false)?;
    let before = owner.to_character()?;
    assert!(owner.deposit_on_ground(&mut garment, ItemId(10)).is_err());
    assert_eq!(owner.to_character()?, before);
    Ok(())
}

/// Rejects a collision outside the moving subtree in both directions.
///
/// # Errors
///
/// Propagates setup or serialization failures.
///
/// # Panics
///
/// Fails if a duplicated descendant goes unnoticed or either record changes.
#[test]
fn unrelated_descendant_collision() -> Result<(), Error> {
    let (mut owner, defs, belt) = player()?;
    owner.set_worn(belt, false)?;
    let mut floor = Clothing::schoolbag(ItemId(10), &defs)?;
    let mut staging = owner.clone();
    staging.deposit_on_ground(&mut floor, belt)?;
    staging.insert(Clothing::schoolbag(ItemId(11), &defs)?)?;
    staging.deposit_on_ground(&mut floor, ItemId(11))?;
    owner.insert(Clothing::schoolbag(ItemId(12), &defs)?)?;
    owner.move_to_bag(ItemId(12), belt)?;
    owner.insert(Clothing::schoolbag(ItemId(13), &defs)?)?;
    let saved = owner.to_character()?;
    let packed = floor.record().to_vec();
    assert_eq!(
        owner.deposit_on_ground(&mut floor, ItemId(13)),
        Err(Error::Field)
    );
    assert_eq!(
        owner.withdraw_from_ground(&mut floor, ItemId(11)),
        Err(Error::Field)
    );
    assert_eq!(owner.to_character()?, saved);
    assert_eq!(floor.record(), packed);
    Ok(())
}

/// Enforces depth and capacity separately from the character count limit.
///
/// # Errors
///
/// Propagates unexpected transfer or serialization failures.
///
/// # Panics
///
/// Fails if a rejected move leaks or a valid move with 33 combined IDs fails.
#[test]
fn independent_budgets() -> Result<(), Error> {
    let (mut owner, defs, _) = player()?;
    let mut floor = Clothing::schoolbag(ItemId(10), &defs)?;
    for id in 11..=41 {
        owner.insert(Clothing::schoolbag(ItemId(id), &defs)?)?;
    }
    owner.move_to_bag(ItemId(11), ItemId(12))?;
    let saved = owner.to_character()?;
    let empty = floor.record().to_vec();
    assert_eq!(
        owner.deposit_on_ground(&mut floor, ItemId(11)),
        Err(Error::Length)
    );
    assert_eq!(owner.to_character()?, saved);
    assert_eq!(floor.record(), empty);
    owner.deposit_on_ground(&mut floor, ItemId(13))?;
    owner.insert(Clothing::schoolbag(ItemId(42), &defs)?)?;
    let full = owner.to_character()?;
    let packed = floor.record().to_vec();
    assert_eq!(
        owner.withdraw_from_ground(&mut floor, ItemId(13)),
        Err(Error::Length)
    );
    assert_eq!(owner.to_character()?, full);
    assert_eq!(floor.record(), packed);
    for id in 14..=27 {
        owner.deposit_on_ground(&mut floor, ItemId(id))?;
    }
    let saved = owner.to_character()?;
    let full = floor.record().to_vec();
    assert_eq!(
        owner.deposit_on_ground(&mut floor, ItemId(28)),
        Err(Error::Length)
    );
    assert_eq!(owner.to_character()?, saved);
    assert_eq!(floor.record(), full);
    Ok(())
}
