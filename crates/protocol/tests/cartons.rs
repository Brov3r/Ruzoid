//! Source-derived carton records and inventory notifications without capture credit.

use protocol::{
    character::{Benefits, Clothing, Definitions, Inventory, initial},
    connected::OnlineId,
    create::CreatePlayer,
    equipment::{Actor, Container, Group, Hand, ItemId, Packet, Source},
    login::Error,
};

/// Returns a character with no possessions and stable local dictionary references.
///
/// # Errors
///
/// Propagates an incompatible editor fixture or an invalid character save.
fn player() -> Result<(Inventory, Definitions), Error> {
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    request.worn.clear();
    let mut defs = Definitions::default();
    defs.professions
        .insert(request.profession.into(), Benefits::default());
    defs.clothing.insert(
        "Bag_Schoolbag".into(),
        (43, "Bag_SchoolBag".into(), "base:back".into()),
    );
    defs.clothing
        .insert("Comb".into(), (44, String::new(), String::new()));
    defs.clothing
        .insert("Moveable".into(), (54, String::new(), String::new()));
    let save = initial(&request, [1200.5, 3400.5, 0.0], &defs)?;
    Ok((Inventory::from_character(&save, &defs)?, defs))
}

/// Checks the four script keys and fixed item fields in an actor's pickup and placement.
///
/// # Errors
///
/// Propagates fixture, packet, dictionary or inventory failures.
///
/// # Panics
///
/// Fails if the saved item, framing, ownership or sprite changes across a reload.
#[test]
fn inventory_notifications() -> Result<(), Box<dyn std::error::Error>> {
    let (mut owner, defs) = player()?;
    let empty = owner.to_character()?;
    let target = Container::Inventory(Actor::Online(OnlineId(4)));
    let id = ItemId(700);
    for (sprite, suffix) in (95248..=95251).zip(16..=19) {
        let carton = Clothing::carton(id, sprite, &defs)?;
        let mut expected =
            b"\x00\x36\xff\x00\x00\x02\xbc\x40\x02\x00\x20\x88\x00\x07Cartbox".to_vec();
        expected.extend(2.0_f32.to_be_bytes());
        expected.extend(0.0_f32.to_be_bytes());
        expected.extend(23_i16.to_be_bytes());
        expected.extend(format!("furniture_storage_02_{suffix}").bytes());
        expected.push(0);
        assert_eq!(carton.record(), expected);
        let add = Packet::Add {
            target,
            groups: vec![Group {
                item: carton.item(),
                second: None,
            }],
        };
        let body = add.encode()?;
        assert_eq!(
            &body[..16],
            &[134, 0, 125, 7, 0, 4, 0, 1, 0, 0, 0, 1, 0, 0, 0, 55]
        );
        assert_eq!(&body[16..], expected);
        assert!(Packet::decode(&body, Source::Server)? == add);
        owner.insert(carton)?;
        let mut loaded = Inventory::from_character(&owner.to_character()?, &defs)?;
        let item = loaded.take(id)?;
        assert_eq!(item.carton_sprite(), Some(sprite));
        assert_eq!(item.record(), expected);
        let remove = Packet::Remove {
            target,
            item: item.id(),
        };
        let body = remove.encode()?;
        assert_eq!(body, [134, 0, 126, 7, 0, 4, 0, 1, 0, 0, 2, 188]);
        assert!(Packet::decode(&body, Source::Server)? == remove);
        assert_eq!(loaded.to_character()?, empty);
        owner = loaded;
    }
    Ok(())
}

/// Checks saved crate names, weights, keys and identity through a character reload.
///
/// # Errors
///
/// Propagates valid inventory or record failures.
///
/// # Panics
///
/// Fails on mismatched metadata, a substituted weight or a lost inventory owner.
#[test]
fn crate_records() -> Result<(), Error> {
    let (mut owner, defs) = player()?;
    let id = ItemId(707);
    for (sprite, name, weight, key) in [
        (54307, "Small Crate", 2.0_f32, "location_shop_greenes_01_35"),
        (95260, "Small Chest", 3.0, "furniture_storage_02_28"),
        (5136, "Crate", 7.5, "carpentry_01_16"),
        (5139, "Crate", 7.5, "carpentry_01_19"),
        (
            193536,
            "Military Crate",
            7.5,
            "location_military_generic_01_0",
        ),
        (
            193537,
            "Military Crate",
            7.5,
            "location_military_generic_01_1",
        ),
        (
            193544,
            "Military Crate",
            7.5,
            "location_military_generic_01_8",
        ),
        (
            193545,
            "Military Crate",
            7.5,
            "location_military_generic_01_9",
        ),
    ] {
        let item = Clothing::carton(id, sprite, &defs)?;
        let record = item.record();
        let offset = 14 + name.len();
        assert_eq!(&record[14..offset], name.as_bytes());
        assert_eq!(&record[offset..offset + 4], &weight.to_be_bytes());
        assert_eq!(&record[offset + 10..record.len() - 1], key.as_bytes());
        let mut tampered = record.to_vec();
        tampered[offset] ^= 1;
        assert!(Clothing::from_record(&tampered, &defs).is_err());
        owner.insert(item)?;
        owner = Inventory::from_character(&owner.to_character()?, &defs)?;
        assert_eq!(owner.take(id)?.carton_sprite(), Some(sprite));
    }
    Ok(())
}

/// Requires canonical sprite keys, intact fields and an unambiguous script ID.
///
/// # Errors
///
/// Propagates fixture or valid item construction failures.
///
/// # Panics
///
/// Fails when a malformed item is issued or accepted on reload.
#[test]
fn strict_fields() -> Result<(), Error> {
    let (_, mut defs) = player()?;
    let id = ItemId(700);
    for sprite in [i32::MIN, 95247, 95252, i32::MAX] {
        assert!(Clothing::carton(id, sprite, &defs).is_err());
    }
    assert!(Clothing::carton(ItemId(0), 95248, &defs).is_err());
    let carton = Clothing::carton(id, 95248, &defs)?;
    let record = carton.record();
    for end in 0..record.len() {
        assert!(Clothing::from_record(&record[..end], &defs).is_err());
    }
    for offset in 7..record.len() {
        let mut corrupt = record.to_vec();
        corrupt[offset] ^= 0x80;
        assert!(Clothing::from_record(&corrupt, &defs).is_err());
    }
    assert!(Clothing::from_record(&[record, &[0]].concat(), &defs).is_err());
    defs.clothing.remove("Moveable");
    assert!(Clothing::from_record(record, &defs).is_err());
    defs.clothing
        .insert("Moveable".into(), (44, String::new(), String::new()));
    assert!(Clothing::carton(id, 95248, &defs).is_err());
    Ok(())
}

/// Rejects editor grants, clothing slots, hand references and bag transfers.
///
/// # Errors
///
/// Propagates failure to build the valid baseline inventory or save.
///
/// # Panics
///
/// Fails on an unauthorized action, a partial change or a forged held instance.
#[test]
fn root_only() -> Result<(), Error> {
    let (mut owner, defs) = player()?;
    let id = ItemId(700);
    let bag = ItemId(701);
    let carton = Clothing::carton(id, 95251, &defs)?;
    owner.insert(Clothing::schoolbag(bag, &defs)?)?;
    owner.insert(carton.clone())?;
    let before = owner.to_character()?;
    assert!(owner.set_worn(id, true).is_err());
    for hand in [Hand::Primary, Hand::Secondary, Hand::Both] {
        assert!(owner.equip(id, hand).is_err());
    }
    assert!(owner.move_to_bag(bag, id).is_err());
    assert_eq!(owner.to_character()?, before);
    assert!(Clothing::loot(id, "Moveable", &defs).is_err());
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    request.worn.truncate(1);
    request.worn[0].kind = "Moveable";
    assert!(initial(&request, [1200.5, 3400.5, 0.0], &defs).is_err());

    owner.take(id)?;
    let comb = Clothing::loot(id, "Comb", &defs)?;
    assert_eq!(comb.carton_sprite(), None);
    owner.insert(comb.clone())?;
    owner.equip(id, Hand::Primary)?;
    let mut forged = owner.to_character()?;
    let at = forged
        .windows(comb.record().len())
        .position(|r| r == comb.record())
        .unwrap();
    forged[at - 4..at].copy_from_slice(&55_i32.to_be_bytes());
    forged.splice(
        at..at + comb.record().len(),
        carton.record().iter().copied(),
    );
    assert!(Inventory::from_character(&forged, &defs).is_err());
    Ok(())
}
