//! Source-derived hand, worn layer and save checks without traffic coverage markers.

use protocol::{
    character::{Benefits, Clothing, Definitions, Inventory, initial},
    connected::OnlineId,
    create::CreatePlayer,
    equipment::{ActionId, Hand, Hands, ItemId, Packet, Source, Unequip},
    login::Error,
};

/// Builds five starter garments and registers the server-only schoolbag definition.
///
/// # Errors
///
/// Propagates an invalid editor fixture, dictionary, save or inventory.
///
/// # Panics
///
/// Fails if the fixture has more than 32,767 entries.
fn starter() -> Result<(Inventory, Definitions), Error> {
    let request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    let mut defs = Definitions::default();
    defs.professions
        .insert(request.profession.to_owned(), Benefits::default());
    for (index, item) in request.worn.iter().enumerate() {
        let asset = if item.kind == "Belt2" {
            "Belt"
        } else {
            item.kind
        };
        defs.clothing.insert(
            item.kind.to_owned(),
            (
                i16::try_from(index).unwrap(),
                asset.to_owned(),
                item.location.to_owned(),
            ),
        );
    }
    defs.clothing.insert(
        "Bag_Schoolbag".into(),
        (43, "Bag_SchoolBag".into(), "base:back".into()),
    );
    let save = initial(&request, [1.5, 2.5, 0.0], &defs)?;
    Ok((Inventory::from_character(&save, &defs)?, defs))
}

/// Checks transitions, staging isolation, idempotency and mutual exclusion.
///
/// # Errors
///
/// Propagates any unexpected failure to equip, clear or persist the starter items.
///
/// # Panics
///
/// Fails if hand identities, worn state or the number of owned items diverges.
#[test]
fn occupancy() -> Result<(), Error> {
    let (original, defs) = starter()?;
    let mut inv = original.clone();
    let a = inv.items()[0].id();
    let b = inv.items()[1].id();
    assert!(inv.equip(a, Hand::Primary)?);
    assert!(!inv.equip(a, Hand::Primary)?);
    assert!(inv.equip(b, Hand::Secondary)?);
    assert_eq!(inv.hand_ids(), [Some(a), Some(b)]);
    assert!(!inv.worn(a) && !inv.worn(b));
    assert!(!inv.can_wear(a));
    assert!(inv.set_worn(a, true).is_err());
    let saved = inv.to_character()?;
    assert_eq!(
        Inventory::from_character(&saved, &defs)?.hand_ids(),
        inv.hand_ids()
    );
    assert!(inv.equip(ItemId(-1), Hand::Both).is_err());
    assert!(inv.clear_hands(ItemId(-1)).is_err());
    assert_eq!(inv.to_character()?, saved);
    assert!(inv.equip(a, Hand::Secondary)?);
    assert_eq!(inv.hand_ids(), [None, Some(a)]);
    assert!(inv.equip(a, Hand::Both)?);
    assert_eq!(inv.hand_ids(), [Some(a); 2]);
    assert!(inv.equip(a, Hand::Primary)?);
    assert_eq!(inv.hand_ids(), [Some(a), None]);
    assert!(inv.equip(a, Hand::Both)?);
    assert!(inv.equip(b, Hand::Secondary)?);
    assert_eq!(inv.hand_ids(), [None, Some(b)]);
    assert!(inv.equip(a, Hand::Primary)?);
    assert!(inv.clear_hands(b)?);
    assert_eq!(inv.hand_ids(), [Some(a), None]);
    assert!(!inv.clear_hands(b)?);
    assert!(inv.equip(a, Hand::Both)?);
    assert!(inv.clear_hands(a)?);
    assert_eq!(inv.hand_ids(), [None; 2]);
    assert!(inv.set_worn(a, true)? && inv.set_worn(b, true)?);
    assert_eq!(inv.to_character()?, original.to_character()?);
    assert_eq!(original.hand_ids(), [None; 2]);
    Ok(())
}

/// Checks both big-endian index pairs against independent A670 save boundaries.
///
/// # Errors
///
/// Propagates unexpected save or reload failures.
///
/// # Panics
///
/// Fails on a stale index, lost reference or an accepted malformed index pair.
#[test]
fn save_indices() -> Result<(), Error> {
    let (mut inv, defs) = starter()?;
    let held = inv.items()[3].id();
    let belt = inv.items()[0].id();
    inv.equip(held, Hand::Both)?;
    let saved = inv.to_character()?;
    // The local A670 save has a fixed XP boundary and a fixed player trailer.
    let first = 3147;
    let second = saved.len() - 86;
    assert_eq!(&saved[first..first + 8], &[0, 0, 0, 3, 0, 0, 0, 3]);
    assert_eq!(&saved[second..second + 4], &[0, 3, 0, 3]);
    for (wide, narrow) in [(0, 0), (2, 3), (3, 2), (5, 5), (-2, -2), (-2, -1), (-1, -2)] {
        let mut bad = saved.clone();
        bad[first..first + 4].copy_from_slice(&i32::to_be_bytes(wide));
        bad[second..second + 2].copy_from_slice(&i16::to_be_bytes(narrow));
        assert!(Inventory::from_character(&bad, &defs).is_err());
    }
    let mut loaded = Inventory::from_character(&saved, &defs)?;
    assert_eq!(loaded.hand_ids(), [Some(held); 2]);
    let belt = loaded.take(belt)?;
    assert_eq!(belt.record().len(), 56);
    let reordered = loaded.to_character()?;
    assert_eq!(
        &reordered[first - 64..first - 56],
        &[0, 0, 0, 2, 0, 0, 0, 2]
    );
    assert_eq!(
        &reordered[reordered.len() - 86..reordered.len() - 82],
        &[0, 2, 0, 2]
    );
    let mut loaded = Inventory::from_character(&reordered, &defs)?;
    assert_eq!(loaded.hand_ids(), [Some(held); 2]);
    let removed = loaded.take(held)?;
    assert_eq!(loaded.hand_ids(), [None; 2]);
    loaded.insert(removed)?;
    assert!(!Inventory::from_character(&loaded.to_character()?, &defs)?.held(held));
    Ok(())
}

/// Checks the repeated visual independently of the size-prefixed item.
///
/// # Errors
///
/// Propagates unexpected production codec errors.
///
/// # Panics
///
/// Fails if the extra visual includes subtype fields, shared hands repeat an item,
/// or inconsistent flags, lengths or visual bytes pass decoding.
#[test]
fn held_visual() -> Result<(), Box<dyn std::error::Error>> {
    let (mut inv, _) = starter()?;
    let player = OnlineId(4);
    let save = inv.to_character()?;
    let belt = inv.items()[0].id();
    inv.equip(belt, Hand::Both)?;
    let mut expected = vec![0x86, 0, 19, 0, 4, 1, 0, 0, 0, 56];
    expected.extend_from_slice(&save[239..295]);
    expected.push(1);
    expected.extend_from_slice(&save[247..282]);
    expected.push(2);
    assert_eq!(inv.sync_hands(player)?, expected);
    assert_eq!(inv.sync_public_hands(player)?, expected);
    assert_eq!(
        Hands::decode(&expected, Source::Server)?.encode()?,
        expected
    );
    for end in 0..expected.len() {
        assert!(Hands::decode(&expected[..end], Source::Server).is_err());
    }
    for offset in [17, 66, 67, 80] {
        let mut bad = expected.clone();
        bad[offset] ^= 1;
        assert!(Hands::decode(&bad, Source::Server).is_err());
    }
    expected.push(0);
    assert!(Hands::decode(&expected, Source::Server).is_err());
    assert!(inv.sync_hands(OnlineId(1024)).is_err());
    assert!(inv.sync_public_hands(OnlineId(-1)).is_err());
    Ok(())
}

/// Checks that a bag's children are absent from public ID 17 and ID 19.
///
/// # Errors
///
/// Propagates failure to build or serialize a valid bag or move a layer into it.
///
/// # Panics
///
/// Fails on any leaked child, invalid ownership change or stale hand index.
#[test]
fn private_bag() -> Result<(), Box<dyn std::error::Error>> {
    let (mut inv, defs) = starter()?;
    let player = OnlineId(4);
    let bag = ItemId(i32::MAX);
    let child = inv.items()[0].id();
    inv.insert(Clothing::schoolbag(bag, &defs)?)?;
    inv.set_worn(child, false)?;
    inv.set_worn(bag, true)?;
    let empty = inv.sync_clothing(player)?;
    inv.move_to_bag(bag, child)?;
    assert!(inv.equip(child, Hand::Primary).is_err());
    assert_eq!(inv.sync_clothing(player)?, empty);
    let Packet::Clothing { items, .. } = Packet::decode(&empty, Source::Server)? else {
        panic!("expected ID 17")
    };
    let last = items.last().unwrap();
    assert_eq!(
        (last.id, last.kind, last.location),
        (bag, "Base.Bag_Schoolbag", "base:back")
    );
    let visuals = inv.sync_visuals(player)?;
    assert_eq!(visuals.len(), 7 + 4 * 230 + 218);
    assert_eq!(&visuals[6 + 4 * 230..], &[0; 219]);
    let report = inv.sync_visuals(OnlineId(0))?;
    assert!(inv.matches_worn_report(&report)?);
    assert!(inv.matches_worn_report(&inv.sync_clothing(OnlineId(0))?)?);
    let mut invalid = report.clone();
    invalid[6 + 4 * 230 + 217] = 1;
    assert!(inv.matches_worn_report(&invalid).is_err());
    assert!(
        inv.matches_worn_report(&report[..report.len() - 1])
            .is_err()
    );
    assert!(inv.matches_worn_report(&visuals).is_err());
    inv.equip(bag, Hand::Both)?;
    let owner = inv.sync_hands(player)?;
    let public = inv.sync_public_hands(player)?;
    assert!(owner.len() > public.len());
    for (wire, private) in [(&owner, true), (&public, false)] {
        let Hands::State {
            primary: Some(first),
            secondary: Some(second),
            ..
        } = Hands::decode(wire, Source::Server)?
        else {
            panic!("expected two occupied hands")
        };
        assert!(first == second);
        assert_eq!(first.id, bag);
        let mut record = first.registry.to_be_bytes().to_vec();
        record.push(255);
        record.extend(bag.0.to_be_bytes());
        record.extend_from_slice(first.fields);
        assert_eq!(
            Clothing::from_record(&record, &defs)?
                .ids()
                .any(|id| id == child),
            private
        );
    }
    let mut restored = Inventory::from_character(&inv.to_character()?, &defs)?;
    assert!(restored.in_bag(bag, child).is_some());
    assert_eq!(restored.hand_ids(), [Some(bag); 2]);
    restored.move_from_bag(bag, child)?;
    assert_eq!(restored.sync_hands(player)?, public);
    assert!(restored.move_to_bag(bag, bag).is_err());
    Ok(())
}

/// Checks the zero-layer forms and condition order after inventory reordering.
///
/// # Errors
///
/// Propagates unexpected inventory or packet construction failures.
///
/// # Panics
///
/// Fails on a lost layer, changed rendering order, wrong condition or invalid actor.
#[test]
fn layer_order() -> Result<(), Box<dyn std::error::Error>> {
    let (mut inv, _) = starter()?;
    let actor = OnlineId(4);
    let mut expected = vec![0x86, 0, 18, 0, 4, 5];
    for condition in [10_i32, 10, 10, 24, 10] {
        expected.extend([0; 217]);
        expected.push(1);
        expected.extend([0; 8]);
        expected.extend(condition.to_be_bytes());
    }
    expected.push(0);
    let original = inv.sync_clothing(actor)?;
    assert_eq!(inv.sync_visuals(actor)?, expected);
    assert_eq!(
        Packet::decode(&expected, Source::Server)?.encode()?,
        expected
    );
    let shoes = inv.items()[3].id();
    let removed = inv.take(shoes)?;
    inv.insert(removed)?;
    inv.set_worn(shoes, true)?;
    assert_eq!(inv.sync_clothing(actor)?, original);
    assert_eq!(inv.sync_visuals(actor)?, expected);
    for id in inv.ids().collect::<Vec<_>>() {
        inv.set_worn(id, false)?;
    }
    assert_eq!(inv.sync_clothing(actor)?, [0x86, 0, 17, 0, 4, 0]);
    assert_eq!(inv.sync_visuals(actor)?, [0x86, 0, 18, 0, 4, 0, 0]);
    assert!(inv.matches_worn_report(&[0x86, 0, 17, 0, 0, 0])?);
    assert!(inv.matches_worn_report(&[0x86, 0, 18, 0, 0, 0, 0])?);
    assert!(inv.matches_worn_report(&[0x86, 0, 17, 0, 0, 0, 0]).is_err());
    assert!(inv.sync_clothing(OnlineId(-1)).is_err());
    assert!(inv.sync_visuals(OnlineId(1024)).is_err());
    Ok(())
}

/// Checks captured reports and malformed data after an already divergent layer.
///
/// # Errors
///
/// Propagates an invalid starter save or rejection of a valid fixture.
///
/// # Panics
///
/// Fails if a different inventory, weapon, dirty layer or malformed suffix matches.
#[test]
fn validate_layer_reports() -> Result<(), Error> {
    let (inv, _) = starter()?;
    for body in [
        include_bytes!("fixtures/equipment/clothing.bin").as_slice(),
        include_bytes!("fixtures/equipment/layers-weapon.bin").as_slice(),
    ] {
        assert!(!inv.matches_worn_report(body)?);
        for end in 0..body.len() {
            assert!(inv.matches_worn_report(&body[..end]).is_err());
        }
        assert!(inv.matches_worn_report(&[body, &[0]].concat()).is_err());
    }
    let mut report = inv.sync_visuals(OnlineId(0))?;
    assert!(inv.matches_worn_report(&report)?);
    report[6] = 1;
    assert!(!inv.matches_worn_report(&report)?);
    report[6 + 230 + 4..6 + 230 + 8].copy_from_slice(&f32::NAN.to_be_bytes());
    assert!(inv.matches_worn_report(&report).is_err());
    assert!(
        inv.matches_worn_report(&[0x86, 0, 18, 0, 0, 33, 0])
            .is_err()
    );
    assert!(inv.matches_worn_report(&[0x86, 0, 18, 0, 0, 0, 2]).is_err());
    assert!(inv.matches_worn_report(&[0; 16_385]).is_err());
    Ok(())
}

/// Checks transfer-specific reason strings separately from ordinary unequip.
///
/// # Errors
///
/// Propagates rejection of an expected transfer request.
///
/// # Panics
///
/// Fails if the wrong actor, time, type, reason, length or reference is accepted.
#[test]
fn transfer_unequip() -> Result<(), protocol::equipment::Error> {
    let original = include_bytes!("fixtures/equipment/unequip.bin");
    for reason in ["drop", "place"] {
        let mut body = original[..76].to_vec();
        body.extend(1.0_f64.to_be_bytes());
        body.extend_from_slice(&original[84..93]);
        body.push(1);
        body.extend(u16::try_from(reason.len()).unwrap().to_be_bytes());
        body.extend(reason.as_bytes());
        let request = Unequip::decode_transfer(&body, OnlineId(4))?;
        assert_eq!(request.item, ItemId(700));
        assert_eq!(request.action, ActionId(8));
        assert!(Unequip::decode(&body, OnlineId(4)).is_err());
        assert!(Unequip::decode_transfer(&body, OnlineId(5)).is_err());
        for offset in [3, 76, 93, 96] {
            let mut bad = body.clone();
            bad[offset] = 0;
            assert!(Unequip::decode_transfer(&bad, OnlineId(4)).is_err());
        }
        for end in 0..body.len() {
            assert!(Unequip::decode_transfer(&body[..end], OnlineId(4)).is_err());
        }
        body.push(0);
        assert!(Unequip::decode_transfer(&body, OnlineId(4)).is_err());
    }
    Ok(())
}

/// Confirms that registering a transferable bag does not grant an editor choice.
///
/// # Errors
///
/// Propagates invalid fixture or definition setup.
///
/// # Panics
///
/// Fails if a forged editor request succeeds.
#[test]
fn no_editor_bag() -> Result<(), Error> {
    let (_, defs) = starter()?;
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    request.worn[0].kind = "Bag_Schoolbag";
    request.worn[0].location = "base:back";
    assert!(initial(&request, [1.5, 2.5, 0.0], &defs).is_err());
    Ok(())
}
