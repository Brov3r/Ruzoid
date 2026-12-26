//! Source-derived household item records, excluded from captured packet coverage.

use protocol::{
    character::{Alarm, Benefits, Clothing, Definitions, HOUSEHOLD_ITEMS, Inventory, initial},
    connected::OnlineId,
    create::CreatePlayer,
    equipment::{Actor, Hand, Hands, ItemId, Packet, Source},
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

/// Checks the only optional supply field admitted for loose item adjustment.
///
/// # Errors
///
/// Propagates setup, validation, bag insertion and restoration failures.
///
/// # Panics
///
/// Fails on a malformed angle flag or a lost rotation through nested storage.
#[test]
fn rotated_supply() -> Result<(), Error> {
    let (mut owner, mut defs) = empty_player()?;
    defs.register_plain("Paperclip", 3407, 10)?;
    let bag = ItemId(345);
    owner.insert(Clothing::schoolbag(bag, &defs)?)?;
    for (number, kind) in [(700, "Comb"), (701, "Paperclip")] {
        let id = ItemId(number);
        let plain = Clothing::loot(id, kind, &defs)?;
        assert_eq!(plain.rotation(), None);
        let angles = [0.0, 360.0, 45.5];
        let rotated = plain.with_rotation(angles, &defs)?;
        let bytes = rotated.record();
        assert_eq!(&bytes[7..16], &[64, 66, 0, 32, 0, 0, 0, 0, 0]);
        assert_eq!(
            &bytes[16..],
            angles
                .into_iter()
                .flat_map(f32::to_be_bytes)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            Clothing::from_record(bytes, &defs)?.rotation(),
            Some(angles)
        );
        for end in 0..bytes.len() {
            assert!(Clothing::from_record(&bytes[..end], &defs).is_err());
        }
        assert!(Clothing::from_record(&[bytes, &[0]].concat(), &defs).is_err());
        for bad in [f32::NAN, f32::INFINITY, -1.0, 361.0] {
            assert!(plain.with_rotation([bad, 0.0, 0.0], &defs).is_err());
        }
        owner.insert(rotated)?;
        owner.move_to_bag(bag, id)?;
        owner = Inventory::from_character(&owner.to_character()?, &defs)?;
        owner.move_from_bag(bag, id)?;
        assert_eq!(owner.take(id)?.rotation(), Some(angles));
    }
    assert!(
        owner
            .get(bag)
            .unwrap()
            .with_rotation([0.0; 3], &defs)
            .is_err()
    );
    Ok(())
}

/// Checks the clock's exact save ordering, full consumption and held identity.
///
/// # Errors
///
/// Propagates clock, inventory and save validation failures.
///
/// # Panics
///
/// Fails on an accepted invalid suffix, a disguised ordinary record or a stale hand.
#[test]
fn idle_clock_record() -> Result<(), Error> {
    let (mut owner, mut defs) = empty_player()?;
    assert!(defs.register_plain("AlarmClock2", 77, 1000).is_err());
    defs.clothing
        .insert("AlarmClock2".into(), (77, String::new(), String::new()));
    let id = ItemId(731);
    let setting = Alarm {
        hour: 23,
        minute: 50,
        enabled: true,
        suppressed: -1,
    };
    let clock = Clothing::alarm_clock(id, setting, &defs)?;
    let expected = [
        0, 77, 255, 0, 0, 2, 219, 64, 2, 0, 32, 0, 0, 0, 0, 0, 0, 0, 0, 23, 0, 0, 0, 50, 1, 191,
        128, 0, 0, 255, 255, 255, 255,
    ];
    assert_eq!(clock.record(), expected);
    for end in 0..expected.len() {
        assert!(Clothing::from_record(&expected[..end], &defs).is_err());
    }
    assert!(Clothing::from_record(&[expected.as_slice(), &[0]].concat(), &defs).is_err());
    for (offset, value) in [
        (1, 44),
        (8, 0),
        (19, 24),
        (23, 11),
        (24, 2),
        (25, 0),
        (32, 254),
    ] {
        let mut bad = expected;
        bad[offset] = value;
        assert!(Clothing::from_record(&bad, &defs).is_err());
    }
    owner.insert(clock)?;
    owner.equip(id, Hand::Both)?;
    assert!(
        owner
            .set_alarm(
                id,
                Alarm {
                    minute: 60,
                    ..setting
                },
                &defs
            )
            .is_err()
    );
    assert_eq!(owner.get(id).unwrap().alarm(), Some(setting));
    let stopped = Alarm {
        suppressed: 50,
        ..setting
    };
    owner.set_alarm(id, stopped, &defs)?;
    let restored = Inventory::from_character(&owner.to_character()?, &defs)?;
    assert_eq!(restored.hand_ids(), [Some(id); 2]);
    assert_eq!(restored.get(id).unwrap().alarm(), Some(stopped));
    assert!(!restored.can_wear(id));
    Ok(())
}

/// Checks both light limits, the omitted count at one and exhausted-cell persistence.
///
/// # Errors
///
/// Propagates initial setup, transition and save errors.
///
/// # Panics
///
/// Fails on an invalid flag, charge increase, lost hand or active transfer.
#[test]
fn held_light_records() -> Result<(), Error> {
    for (kind, registry, max) in [("Torch", 4535, 142), ("HandTorch", 1927, 166)] {
        let (mut owner, mut defs) = empty_player()?;
        assert!(defs.register_plain(kind, registry, 500).is_err());
        defs.clothing
            .insert(kind.into(), (registry, String::new(), String::new()));
        let id = ItemId(731);
        let light = Clothing::loot(id, kind, &defs)?;
        assert_eq!(light.flashlight(), Some((false, max)));
        let mut bytes = light.record().to_vec();
        assert_eq!(bytes.len(), 20);
        for end in 0..bytes.len() {
            assert!(Clothing::from_record(&bytes[..end], &defs).is_err());
        }
        assert!(Clothing::from_record(&[bytes.as_slice(), &[0]].concat(), &defs).is_err());
        for count in [-1, 1, max + 1] {
            bytes[8..12].copy_from_slice(&count.to_be_bytes());
            assert!(Clothing::from_record(&bytes, &defs).is_err());
        }
        bytes[8..12].copy_from_slice(&0_i32.to_be_bytes());
        bytes[15] = 2;
        assert!(Clothing::from_record(&bytes, &defs).is_err());
        owner.insert(light)?;
        assert!(owner.update_light(id, Some(true), &defs).is_err());
        owner.equip(id, Hand::Both)?;
        assert_eq!(owner.update_light(id, Some(true), &defs)?, (true, max));
        assert!(owner.clear_hands(id).is_err());
        assert!(owner.take(id).is_err());
        owner = Inventory::from_character(&owner.to_character()?, &defs)?;
        for left in (0..max).rev() {
            assert_eq!(owner.update_light(id, None, &defs)?, (left > 0, left));
            let record = owner.get(id).unwrap().record();
            if left == 1 {
                assert_eq!(&record[7..], &[64, 2, 0, 32, 2, 0, 0, 0, 0]);
            } else {
                assert_eq!(&record[8..12], &left.to_be_bytes());
            }
        }
        assert!(owner.update_light(id, Some(true), &defs).is_err());
        let mut restored = Inventory::from_character(&owner.to_character()?, &defs)?;
        assert_eq!(restored.take(id)?.flashlight(), Some((false, 0)));
    }
    Ok(())
}

/// Builds an ID 136 observation for `id` with integer `uses` and script `step`.
fn light_stats(id: ItemId, uses: u16, step: f32) -> Vec<u8> {
    let mut body = vec![0x86, 0, 136, 7, 0, 0];
    body.extend(id.0.to_be_bytes());
    body.extend(10_i32.to_be_bytes());
    body.extend(i32::from(uses).to_be_bytes());
    body.extend((f32::from(uses) * step).to_be_bytes());
    body.push(0);
    body.extend(1.0_f32.to_be_bytes());
    body.extend([0, 0]);
    body
}

/// Checks script-specific fractions and exact integer reconciliation.
///
/// # Errors
///
/// Propagates inventory setup and unexpected message rejections.
///
/// # Panics
///
/// Fails on an accepted wrong shape, unheld instance or changed inventory.
#[test]
fn held_light_stats() -> Result<(), Error> {
    for (kind, registry, max, step) in [
        ("HandTorch", 1927, 166, 0.006_f32),
        ("Torch", 4535, 142, 0.007_f32),
    ] {
        let (mut owner, mut defs) = empty_player()?;
        defs.clothing
            .insert(kind.into(), (registry, String::new(), String::new()));
        let id = ItemId(731);
        owner.insert(Clothing::loot(id, kind, &defs)?)?;
        let full = light_stats(id, max, step);
        assert!(owner.reconcile_light_stats(&full).is_err());
        owner.equip(id, Hand::Both)?;
        owner.update_light(id, Some(true), &defs)?;
        let before = owner.to_character()?;
        let check = |body: &[u8]| owner.reconcile_light_stats(body);
        assert_eq!(check(&full)?, None);
        for uses in [0, 1, max - 1] {
            assert_eq!(
                check(&light_stats(id, uses, step))?,
                Some((id, true, i32::from(max)))
            );
        }
        assert!(check(&light_stats(id, max + 1, step)).is_err());
        assert!(check(&light_stats(ItemId(732), max, step)).is_err());
        for end in 0..full.len() {
            assert!(check(&full[..end]).is_err());
        }
        assert!(check(&[full.as_slice(), &[0]].concat()).is_err());
        for (index, value) in [
            (2, 143),
            (3, 8),
            (5, 1),
            (13, 9),
            (14, 255),
            (22, 1),
            (23, 0),
            (27, 1),
            (28, 1),
        ] {
            let mut bad = full.clone();
            bad[index] = value;
            assert!(check(&bad).is_err(), "offset {index}");
        }
        for fraction in [0.0, 1.0, f32::NAN, f32::INFINITY] {
            let mut bad = full.clone();
            bad[18..22].copy_from_slice(&fraction.to_be_bytes());
            assert!(check(&bad).is_err());
        }
        assert_eq!(owner.to_character()?, before);
    }
    Ok(())
}

/// Constructs a source-derived report for a pristine paperclip owned by `slot`.
fn plain_report(slot: u8) -> Vec<u8> {
    let mut body = vec![0x86, 0, 149, 0, slot, 7, 0, slot, 0, 0, 2, 188];
    for value in [10_i32, 0, -1, 1, 0, 0] {
        body.extend(value.to_be_bytes());
    }
    body.extend([0; 14]); // Taint, material levels and custom color flag.
    body.extend(0xff00_0000_u32.to_be_bytes());
    for value in [0_f32, 0.0, 0.01] {
        body.extend(value.to_be_bytes());
    }
    body.extend([0; 6]); // No pages or custom name.
    body.extend((-1_i32).to_be_bytes());
    body.extend([0; 10]); // Two empty strings and no optional state.
    body
}

/// Checks every applied field independently against a restored ComboItem.
///
/// # Errors
///
/// Propagates setup, validation, serialization or restoration failures.
///
/// # Panics
///
/// Fails if a mismatch is trusted or a class-specific residual triggers a correction.
#[test]
fn plain_field_projection() -> Result<(), Box<dyn std::error::Error>> {
    let (mut owner, mut defs) = empty_player()?;
    defs.register_plain("Paperclip", 3407, 10)?;
    owner.insert(Clothing::loot(ItemId(700), "Paperclip", &defs)?)?;
    let save = owner.to_character()?;
    let restored = Inventory::from_character(&save, &defs)?;
    let check = |body: &[u8]| restored.reconcile_plain_fields(OnlineId(4), &defs, body);
    let report = plain_report(0);
    let reply = plain_report(4);
    assert_eq!(report.len(), 86);
    assert!(check(&report)?.is_none());
    assert!(matches!(
        Packet::decode(&reply, Source::Server)?,
        Packet::ItemFields {
            actor: Actor::Online(OnlineId(4)),
            item: ItemId(700),
            ..
        }
    ));
    for offset in [15, 23, 27, 31, 35, 65, 75, 82] {
        let mut bad = report.clone();
        bad[offset] ^= 1;
        assert_eq!(check(&bad)?.as_deref(), Some(reply.as_slice()));
    }
    for offset in [19, 36, 40, 44, 48, 49, 51, 57, 61, 69] {
        let mut residual = report.clone();
        residual[offset] ^= 1;
        assert!(check(&residual)?.is_none());
    }
    assert_eq!(restored.to_character()?, save);
    Ok(())
}

/// Rejects foreign or malformed ID 149 reports and unsupported saved instances.
///
/// # Errors
///
/// Propagates fixture or dictionary setup failures.
///
/// # Panics
///
/// Fails on acceptance of an invalid length, foreign slot, optional state or registry.
#[test]
fn plain_field_boundaries() -> Result<(), Error> {
    let (mut owner, mut defs) = empty_player()?;
    assert!(
        defs.register_plain_with_condition("Paperclip", 3407, 10, 0)
            .is_err()
    );
    defs.register_plain("Paperclip", 3407, 10)?;
    owner.insert(Clothing::loot(ItemId(700), "Paperclip", &defs)?)?;
    owner.insert(Clothing::loot(ItemId(701), "Comb", &defs)?)?;
    let report = plain_report(0);
    let check = |body: &[u8]| owner.reconcile_plain_fields(OnlineId(4), &defs, body);
    for end in 0..report.len() {
        assert!(check(&report[..end]).is_err());
    }
    assert!(check(&[report.as_slice(), &[0]].concat()).is_err());
    for (offset, value) in [
        (4, 1),
        (7, 1),
        (11, 189),
        (11, 190),
        (80, 1),
        (82, 2),
        (83, 1),
    ] {
        let mut bad = report.clone();
        bad[offset] = value;
        assert!(check(&bad).is_err());
    }
    assert!(check(include_bytes!("fixtures/equipment/fields.bin")).is_err());
    let mut other = Definitions::default();
    other.register_plain("Paperclip", 3407, 100)?;
    assert!(
        owner
            .reconcile_plain_fields(OnlineId(4), &other, &report)
            .is_err()
    );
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

/// Resolves sparse high IDs and rejects conflicting or malformed registrations.
///
/// # Errors
///
/// Propagates an incompatible character or a rejected reviewed supply.
///
/// # Panics
///
/// Fails if a rejected key leaks into the index or a plain item acquires a visual.
#[test]
fn sparse_catalog_records() -> Result<(), Error> {
    let (_, mut defs) = empty_player()?;
    for (name, id, weight) in [
        ("Belt2", 900, 200),
        ("Base.Paperclip", 3407, 10),
        ("Paperclip", 44, 10),
        ("Paperclip", -1, 10),
        ("Paperclip", 3407, 0),
        ("Moveable", 54, 1000),
    ] {
        assert!(defs.register_plain(name, id, weight).is_err());
    }
    defs.register_plain("Paperclip", 3407, 10)?;
    assert!(defs.register_plain("Paperclip", 3408, 10).is_err());
    assert!(defs.register_plain("Nails", 3186, 50).is_err());
    assert!(defs.register_plain("Rope", 3407, 800).is_err());
    defs.register_plain("Rope", 3780, 800)?;
    assert_eq!(defs.plain.keys(), ["Paperclip", "Rope"]);
    let clip = Clothing::loot(ItemId(100), "Paperclip", &defs)?;
    let bytes = [13, 79, 255, 0, 0, 0, 100, 64, 2, 0, 32, 0, 0, 0, 0, 0];
    assert_eq!(clip.record(), bytes);
    for i in [0, 1, 2, 7, 8, 11, 15] {
        let mut bad = bytes;
        bad[i] ^= 1;
        assert!(Clothing::from_record(&bad, &defs).is_err());
    }
    assert!(Clothing::from_record(&bytes, &Definitions::default()).is_err());
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    request.worn.truncate(1);
    request.worn[0].kind = "Paperclip";
    defs.clothing.insert(
        "Paperclip".into(),
        (3407, "Belt".into(), "base:belt".into()),
    );
    assert!(initial(&request, [1200.5, 3400.5, 0.0], &defs).is_err());
    assert!(Clothing::from_record(&bytes, &defs).is_err());
    Ok(())
}

/// Preserves sub-tenth weights through nested bags and character reload.
///
/// # Errors
///
/// Propagates rejected canonical records or a failed save.
///
/// # Panics
///
/// Fails on an overweight insertion, lost hand identity or reversible state leak.
#[test]
fn catalog_fractional_weight() -> Result<(), Error> {
    let (mut owner, mut defs) = empty_player()?;
    defs.register_plain("Nails", 3186, 50)?;
    defs.register_plain("Paperclip", 3407, 10)?;
    defs.register_plain("RippedSheets", 3771, 100)?;
    let (outer, inner) = (ItemId(1), ItemId(2));
    owner.insert(Clothing::schoolbag(outer, &defs)?)?;
    owner.insert_into_bag(outer, Clothing::schoolbag(inner, &defs)?)?;
    // Outer contents weigh exactly 1 + 13 + 0.9 + 0.05 + 5 * 0.01.
    let contents = std::iter::repeat_n("Mirror", 13)
        .chain(std::iter::repeat_n("RippedSheets", 9))
        .chain(["Nails"])
        .chain(std::iter::repeat_n("Paperclip", 5));
    for (id, key) in (3..).zip(contents) {
        owner.insert_into_bag(inner, Clothing::loot(ItemId(id), key, &defs)?)?;
    }
    let save = owner.to_character()?;
    let mut restored = Inventory::from_character(&save, &defs)?;
    let clip = Clothing::loot(ItemId(31), "Paperclip", &defs)?;
    assert_eq!(
        restored.insert_into_bag(inner, clip.clone()),
        Err(Error::Length)
    );
    assert_eq!(restored.to_character()?, save);
    restored.insert(clip)?;
    assert!(!restored.can_wear(ItemId(31)));
    assert!(restored.equip(ItemId(31), Hand::Primary)?);
    let restored = Inventory::from_character(&restored.to_character()?, &defs)?;
    assert_eq!(restored.hand_ids(), [Some(ItemId(31)), None]);
    assert_eq!(restored.get(ItemId(31)).unwrap().item().registry, 3407);
    Ok(())
}
