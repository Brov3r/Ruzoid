//! Synthetic version-253 schoolbags added to a sanitized character request.
//!
//! The captured request supplies starter garments only. None of the bag data
//! below contributes to packet fixture coverage.

use protocol::{
    character::{Benefits, Clothing, Definitions, Inventory, initial},
    connected::OnlineId,
    create::CreatePlayer,
    equipment::{Hand, ItemId},
    login::Error,
};

/// Returns a character, the trusted dictionary and two root garment IDs.
///
/// # Panics
///
/// Fails if the sanitized editor request or the generated save is invalid.
fn player() -> (Inventory, Definitions, ItemId, ItemId) {
    let request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin")).unwrap();
    let mut defs = Definitions::default();
    defs.professions
        .insert(request.profession.into(), Benefits::default());
    for (index, worn) in request.worn.iter().enumerate() {
        let asset = if worn.kind == "Belt2" {
            "Belt"
        } else {
            worn.kind
        };
        defs.clothing.insert(
            worn.kind.into(),
            (
                i16::try_from(index).unwrap(),
                asset.into(),
                worn.location.into(),
            ),
        );
    }
    defs.clothing.insert(
        "Bag_Schoolbag".into(),
        (43, "Bag_SchoolBag".into(), "base:back".into()),
    );
    let save = initial(&request, [12.5, 23.5, 0.0], &defs).unwrap();
    let inventory = Inventory::from_character(&save, &defs).unwrap();
    let belt = inventory.items()[0].id();
    let shirt = inventory.items()[1].id();
    assert_eq!(inventory.items()[1].garment().kind, "Base.Tshirt_PoloTINT");
    (inventory, defs, belt, shirt)
}

/// Returns a detached garment copied from `item` under a distinct test `id`.
///
/// # Panics
///
/// Fails on an invalid source or registry mismatch with `defs`.
fn copy(item: &Clothing, id: i32, defs: &Definitions) -> Clothing {
    let mut bytes = item.record().to_vec();
    bytes[3..7].copy_from_slice(&id.to_be_bytes());
    Clothing::from_record(&bytes, defs).unwrap()
}

/// Checks the canonical schoolbag against an independently assembled byte sequence.
///
/// # Panics
///
/// Fails on an unexpected visual, identity, capacity or accepted malformed input.
#[test]
fn canonical_record() {
    let (_, mut defs, _, _) = player();
    let id = ItemId(701);
    let bag = Clothing::schoolbag(id, &defs).unwrap();
    let mut expected = vec![0, 43, 255, 0, 0, 2, 189, 72, 13];
    expected.extend(b"\x00\x12Base.Bag_Schoolbag\x00\x00\x00\x0dBag_SchoolBag");
    expected.extend([255, 255, 255, 0]);
    expected.extend([0; 10]);
    expected.extend([2, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 70]);
    expected.extend(b"\x00\x0dBag_Schoolbag");
    expected.extend([1, 0, 0, 0, 0, 0, 0, 15]);
    assert!(bag.is_bag());
    assert_eq!(bag.record(), expected);
    assert_eq!(bag.garment().location, "base:back");
    assert_eq!(bag.garment().texture, 0);
    assert_eq!(bag.ids().collect::<Vec<_>>(), [id]);
    for end in 0..expected.len() {
        assert!(Clothing::from_record(&expected[..end], &defs).is_err());
    }
    for offset in [
        1,
        2,
        7,
        8,
        11,
        expected.len() - 25,
        expected.len() - 8,
        expected.len() - 6,
        expected.len() - 1,
    ] {
        let mut bad = expected.clone();
        bad[offset] ^= 1;
        assert!(Clothing::from_record(&bad, &defs).is_err());
    }
    // A forged starter garment suffix must never turn this dictionary key into ordinary clothing.
    let mut fake = expected[..expected.len() - 35].to_vec();
    fake.extend([2, 0, 32, 0, 0, 0, 0, 0, 16, 64, 0, 0, 0]);
    assert!(Clothing::from_record(&fake, &defs).is_err());
    expected.push(0);
    assert!(Clothing::from_record(&expected, &defs).is_err());
    assert!(Clothing::schoolbag(ItemId(0), &defs).is_err());
    defs.clothing.get_mut("Bag_Schoolbag").unwrap().2 = "base:shirt".into();
    assert!(Clothing::schoolbag(id, &defs).is_err());
}

/// Exercises nested moves, save restoration and a bag-to-floor-to-bag transfer.
///
/// # Panics
///
/// Fails on a missing or duplicated item, stale root index, changed weight budget
/// or any partial mutation after a rejected route.
#[test]
fn nested_routes_are_atomic() {
    let (mut owner, defs, belt, shirt) = player();
    let [outer, inner, other] = [ItemId(701), ItemId(702), ItemId(703)];
    for id in [outer, inner, other] {
        owner
            .insert(Clothing::schoolbag(id, &defs).unwrap())
            .unwrap();
    }
    owner.set_worn(outer, true).unwrap();
    assert!(owner.move_to_bag(outer, belt).is_err());
    owner.equip(belt, Hand::Both).unwrap();
    assert!(owner.move_to_bag(outer, belt).is_err());
    owner.clear_hands(belt).unwrap();
    owner.equip(shirt, Hand::Secondary).unwrap();
    let original = owner.to_character().unwrap();
    owner.move_to_bag(outer, inner).unwrap();
    owner.move_to_bag(inner, belt).unwrap();
    assert!(owner.get(belt).is_none());
    assert!(owner.in_bag(outer, belt).is_none());
    assert_eq!(owner.in_bag(inner, belt).unwrap().id(), belt);
    assert!(owner.equip(belt, Hand::Primary).is_err());
    assert!(owner.set_worn(belt, true).is_err());
    let saved = owner.to_character().unwrap();
    assert_eq!(saved.len(), original.len());
    let mut restored = Inventory::from_character(&saved, &defs).unwrap();
    assert_eq!(restored.to_character().unwrap(), saved);
    assert!(restored.worn(outer));
    assert_eq!(restored.hand_ids(), [None, Some(shirt)]);
    assert_eq!(
        restored.get(outer).unwrap().ids().collect::<Vec<_>>(),
        [outer, inner, belt]
    );
    assert!(restored.move_to_bag(inner, other).is_err());
    assert!(restored.move_between_bags(outer, inner, inner).is_err());
    assert!(restored.move_between_bags(inner, inner, belt).is_err());
    assert!(restored.move_from_bag(other, belt).is_err());
    assert!(restored.move_between_bags(inner, shirt, belt).is_err());
    assert_eq!(restored.to_character().unwrap(), saved);
    restored.set_worn(outer, false).unwrap();
    assert!(restored.move_to_bag(inner, outer).is_err());
    assert!(restored.move_to_bag(outer, outer).is_err());
    restored.move_between_bags(inner, outer, belt).unwrap();
    restored.move_between_bags(outer, other, belt).unwrap();
    let dropped = restored.take_from_bag(other, belt).unwrap();
    assert!(!restored.ids().any(|id| id == belt));
    assert!(restored.take_from_bag(other, belt).is_err());
    restored.insert_into_bag(inner, dropped).unwrap();
    restored.move_from_bag(inner, belt).unwrap();
    assert_eq!(restored.ids().filter(|&id| id == belt).count(), 1);
    assert!(restored.can_wear(belt));
    assert_eq!(restored.ids().count(), 8);
}

/// Checks that private bag contents stay out of public clothing and hand projections.
///
/// # Panics
///
/// Fails if moving an item into a held or worn bag changes its observer projection.
#[test]
fn contents_are_private() {
    let (mut owner, defs, belt, _) = player();
    let bag = ItemId(701);
    owner
        .insert(Clothing::schoolbag(bag, &defs).unwrap())
        .unwrap();
    owner.set_worn(belt, false).unwrap();
    owner.set_worn(bag, true).unwrap();
    let actor = OnlineId(7);
    let worn = owner.sync(actor).unwrap();
    owner.move_to_bag(bag, belt).unwrap();
    assert_eq!(owner.sync(actor).unwrap(), worn);
    owner.equip(bag, Hand::Both).unwrap();
    let private = owner.sync_hands(actor).unwrap();
    let public = owner.sync_public_hands(actor).unwrap();
    assert!(private.len() > public.len());
    assert!(owner.in_bag(bag, belt).is_some());
    owner.move_from_bag(bag, belt).unwrap();
    assert_eq!(owner.sync_hands(actor).unwrap(), public);
    assert_eq!(owner.sync_public_hands(actor).unwrap(), public);
}

/// Checks duplicate IDs across siblings, ancestors, inventory roots and imported trees.
///
/// # Panics
///
/// Fails on an accepted collision, changed inventory or invalid synthetic data.
#[test]
fn duplicates_never_enter_a_tree() {
    let (mut owner, defs, belt, shirt) = player();
    let bag = ItemId(701);
    owner
        .insert(Clothing::schoolbag(bag, &defs).unwrap())
        .unwrap();
    owner.set_worn(belt, false).unwrap();
    owner.move_to_bag(bag, belt).unwrap();
    let child = owner.in_bag(bag, belt).unwrap().clone();
    let saved = owner.to_character().unwrap();
    assert!(owner.insert(child.clone()).is_err());
    assert!(owner.insert_into_bag(bag, child.clone()).is_err());
    let mut other = owner.clone();
    let imported = other.take(bag).unwrap();
    other.insert(child.clone()).unwrap();
    assert!(other.insert(imported).is_err());
    assert_eq!(owner.to_character().unwrap(), saved);
    let child_start = saved
        .windows(child.record().len())
        .position(|record| record == child.record())
        .unwrap();
    for collision in [bag, shirt] {
        let mut corrupt = saved.clone();
        corrupt[child_start + 3..child_start + 7].copy_from_slice(&collision.0.to_be_bytes());
        assert!(Inventory::from_character(&corrupt, &defs).is_err());
    }
    let mut siblings = owner.get(bag).unwrap().record().to_vec();
    let child_group = siblings.len() - child.record().len() - 13;
    siblings[child_group - 1] = 2;
    let duplicate = siblings[child_group..siblings.len() - 5].to_vec();
    siblings.splice(child_group..child_group, duplicate);
    assert!(Clothing::from_record(&siblings, &defs).is_err());
}

/// Checks exact capacity, nested load and character-wide count boundaries.
///
/// # Panics
///
/// Fails if a bag exceeds 15 units or a character exceeds 32 total items.
#[test]
fn ancestor_weight_and_global_count() {
    let (mut owner, defs, belt, shirt) = player();
    let [outer, inner] = [ItemId(701), ItemId(702)];
    owner
        .insert(Clothing::schoolbag(outer, &defs).unwrap())
        .unwrap();
    owner
        .insert_into_bag(outer, Clothing::schoolbag(inner, &defs).unwrap())
        .unwrap();
    let template = owner.get(shirt).unwrap().clone();
    for id in 720..734 {
        owner
            .insert_into_bag(inner, copy(&template, id, &defs))
            .unwrap();
    }
    let before = owner.to_character().unwrap();
    assert!(
        owner
            .insert_into_bag(inner, copy(&template, 734, &defs))
            .is_err()
    );
    assert_eq!(owner.to_character().unwrap(), before);
    owner.move_from_bag(outer, inner).unwrap();
    owner
        .insert_into_bag(inner, copy(&template, 734, &defs))
        .unwrap();
    assert!(owner.move_to_bag(outer, inner).is_err());
    let light = owner.get(belt).unwrap().clone();
    for id in 740..750 {
        owner
            .insert_into_bag(outer, copy(&light, id, &defs))
            .unwrap();
    }
    assert_eq!(owner.ids().count(), 32);
    assert!(
        owner
            .insert_into_bag(outer, copy(&light, 750, &defs))
            .is_err()
    );
    assert!(owner.insert(copy(&light, 750, &defs)).is_err());
    let reloaded = Inventory::from_character(&owner.to_character().unwrap(), &defs).unwrap();
    assert_eq!(reloaded.ids().count(), 32);
}

/// Checks the 4096-byte transfer bound independently of weight and item count.
///
/// # Panics
///
/// Fails if large visual records can make a bag impossible to send or if
/// refusing the last group modifies an existing item.
#[test]
fn bag_must_fit_a_single_transfer_record() {
    let (mut owner, mut defs, belt, _) = player();
    let bag = ItemId(701);
    owner
        .insert(Clothing::schoolbag(bag, &defs).unwrap())
        .unwrap();
    let mut expanded = owner.get(belt).unwrap().record().to_vec();
    let start = expanded
        .windows(6)
        .position(|part| part == b"\x00\x04Belt")
        .unwrap();
    let asset = "V".repeat(256);
    defs.clothing.get_mut("Belt2").unwrap().1.clone_from(&asset);
    expanded.splice(start..start + 6, [1, 0].into_iter().chain(asset.bytes()));
    let template = Clothing::from_record(&expanded, &defs).unwrap();
    let limit = (4096 - owner.get(bag).unwrap().record().len()) / (8 + template.record().len());
    assert!(limit < 20);
    for offset in 0..limit {
        let id = 720 + i32::try_from(offset).unwrap();
        owner
            .insert_into_bag(bag, copy(&template, id, &defs))
            .unwrap();
    }
    let before = owner.to_character().unwrap();
    assert_eq!(
        owner.insert_into_bag(bag, copy(&template, 750, &defs)),
        Err(Error::Length)
    );
    assert_eq!(owner.to_character().unwrap(), before);
}
