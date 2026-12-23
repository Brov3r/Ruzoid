//! Source-derived household item records, excluded from captured packet coverage.

use protocol::{
    character::{Benefits, Clothing, Definitions, HOUSEHOLD_ITEMS, Inventory, initial},
    connected::OnlineId,
    create::CreatePlayer,
    equipment::{Hand, Hands, ItemId, Source},
    login::Error,
    objects::{Square, floor_item},
};

/// Returns an empty inventory and the supported test dictionary.
///
/// # Errors
///
/// Propagates an incompatible character request or resulting save.
fn empty_player() -> Result<(Inventory, Definitions), Error> {
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    request.worn.clear();
    let mut defs = Definitions::default();
    defs.professions
        .insert(request.profession.into(), Benefits::default());
    defs.clothing
        .insert("Belt2".into(), (0, "Belt".into(), "base:belt".into()));
    defs.clothing.insert(
        "Bag_Schoolbag".into(),
        (43, "Bag_SchoolBag".into(), "base:back".into()),
    );
    for (id, &(key, _)) in (44_i16..).zip(HOUSEHOLD_ITEMS) {
        defs.clothing
            .insert(key.into(), (id, String::new(), String::new()));
    }
    let save = initial(&request, [1200.5, 3400.5, 0.0], &defs)?;
    Ok((Inventory::from_character(&save, &defs)?, defs))
}

/// Verifies a pristine ComboItem and rejects malformed or ambiguous forms.
///
/// # Errors
///
/// Propagates a failure to construct or read the supported record.
///
/// # Panics
///
/// Fails on an unexpected extension, a partial read or a wrong registry binding.
#[test]
fn exact_plain_record() -> Result<(), Error> {
    let (_, mut defs) = empty_player()?;
    let comb = Clothing::loot(ItemId(700), "Comb", &defs)?;
    let mut record = [0, 44, 255, 0, 0, 2, 188, 64, 2, 0, 32, 0, 0, 0, 0, 0];
    assert_eq!(comb.record(), record);
    for end in 0..record.len() {
        assert!(Clothing::from_record(&record[..end], &defs).is_err());
    }
    assert!(Clothing::from_record(&[record.as_slice(), &[0]].concat(), &defs).is_err());
    for i in 7..record.len() {
        let mut bad = record;
        bad[i] ^= 1;
        assert!(Clothing::from_record(&bad, &defs).is_err());
    }
    for registry in [0, 43, 255] {
        record[1] = registry;
        assert!(Clothing::from_record(&record, &defs).is_err());
    }
    defs.clothing
        .insert("Duplicate".into(), (44, String::new(), String::new()));
    assert!(Clothing::from_record(comb.record(), &defs).is_err());
    assert!(Clothing::loot(ItemId(1), "Comb", &defs).is_err());
    Ok(())
}

/// Ordinary loot may be held and dropped, without contributing a worn layer.
///
/// # Errors
///
/// Propagates invalid records, hand or floor framing and failed save restoration.
///
/// # Panics
///
/// Fails on lost ownership, a false clothing visual or an incorrect embedded record.
#[test]
fn plain_hands_and_floor() -> Result<(), Box<dyn std::error::Error>> {
    let (mut owner, defs) = empty_player()?;
    let actor = OnlineId(4);
    let square = Square {
        x: 1200,
        y: 3400,
        z: 0,
    };
    for (n, &(key, _)) in (700..).zip(HOUSEHOLD_ITEMS) {
        let id = ItemId(n);
        owner.insert(Clothing::loot(id, key, &defs)?)?;
        assert!(!owner.can_wear(id));
        assert!(owner.set_worn(id, true).is_err());
        assert!(owner.equip(id, Hand::Secondary)?);
        let mut restored = Inventory::from_character(&owner.to_character()?, &defs)?;
        assert_eq!(restored.hand_ids(), [None, Some(id)]);
        assert_eq!(restored.worn_items().count(), 0);
        let hand = restored.sync_hands(actor)?;
        assert_eq!(restored.sync_public_hands(actor)?, hand);
        assert!(matches!(
            Hands::decode(&hand, Source::Server)?,
            Hands::State { player, primary: None, secondary: Some(item) }
                if player == actor && item.id == id && item.fields[0] & 8 == 0
        ));
        let loose = restored.take(id)?;
        assert_eq!(restored.hand_ids(), [None, None]);
        let floor = floor_item(loose.item(), square, 0, [0.5, 0.5, 0.0], 1.0)?;
        assert_eq!(&floor[29..45], loose.record());
        assert_eq!(Clothing::from_record(&floor[29..45], &defs)?.id(), id);
        owner = restored;
    }
    Ok(())
}

/// Editor submissions and save references cannot turn an ordinary item into clothing.
///
/// # Errors
///
/// Propagates failures building a valid mixed inventory and editor request.
///
/// # Panics
///
/// Fails if a forged reference loads or the test cannot locate the worn belt.
#[test]
fn reject_forged_worn_entry() -> Result<(), Error> {
    let (mut owner, mut defs) = empty_player()?;
    owner.insert(Clothing::loot(ItemId(1), "Belt2", &defs)?)?;
    owner.insert(Clothing::loot(ItemId(2), "Comb", &defs)?)?;
    owner.set_worn(ItemId(1), true)?;
    let mut save = owner.to_character()?;
    let slot = b"base:belt";
    let at = save.windows(slot.len()).position(|s| s == slot).unwrap();
    save.splice(at - 2..at + slot.len() + 2, [0, 0, 0, 1]);
    assert!(Inventory::from_character(&save, &defs).is_err());

    let mut editor = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    editor.worn.truncate(1);
    editor.worn[0].kind = "Comb";
    // Even an inconsistent dictionary must not bypass the editor exclusion.
    defs.clothing
        .insert("Comb".into(), (44, "Comb".into(), "base:belt".into()));
    assert!(initial(&editor, [1200.5, 3400.5, 0.0], &defs).is_err());
    assert!(Clothing::loot(ItemId(2), "Comb", &defs).is_err());
    Ok(())
}

/// Household weights count against every enclosing bag in tenths of a unit.
///
/// # Errors
///
/// Propagates an unexpected rejection of a legal group or failed reload.
///
/// # Panics
///
/// Fails if the exact outer capacity is miscalculated or an overweight edit leaks.
#[test]
fn nested_household_weight() -> Result<(), Error> {
    let (mut owner, defs) = empty_player()?;
    let (outer, inner) = (ItemId(1), ItemId(2));
    owner.insert(Clothing::schoolbag(outer, &defs)?)?;
    owner.insert_into_bag(outer, Clothing::schoolbag(inner, &defs)?)?;
    let contents = std::iter::repeat_n("Mirror", 13).chain(["Toothbrush", "Corkscrew", "Spatula"]);
    for (id, key) in (3..).zip(contents) {
        owner.insert_into_bag(inner, Clothing::loot(ItemId(id), key, &defs)?)?;
    }
    let full = owner.to_character()?;
    let mut restored = Inventory::from_character(&full, &defs)?;
    let extra = Clothing::loot(ItemId(19), "Sponge", &defs)?;
    assert_eq!(restored.insert_into_bag(inner, extra), Err(Error::Length));
    assert_eq!(restored.to_character()?, full);
    Ok(())
}
