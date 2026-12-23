//! Inventory ownership, timed removal and observer updates for version-253 survivors.
mod coverage;

use protocol::{
    character::{Benefits, Clothing, Definitions, Inventory, initial},
    connected::{BareHandsId, OnlineId, RemotePlayer},
    create::CreatePlayer,
    equipment::{ActionId, Actor, ItemId, Packet, Source, Unequip, Wear},
    login::Error,
};

/// Builds A670 clothing with known instance numbers for repeatable operations.
///
/// # Errors
///
/// Propagates an invalid editor fixture or failed save construction.
///
/// # Panics
///
/// Fails on an unexpected change to the inventory boundary or record lengths.
fn starter() -> Result<(Vec<u8>, Definitions), Error> {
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
    let mut save = initial(&request, [1200.5, 3400.25, 0.0], &defs)?;
    let mut group = 231;
    for id in 700_i32..705 {
        let size = u32::from_be_bytes(save[group + 4..group + 8].try_into().unwrap());
        save[group + 11..group + 15].copy_from_slice(&id.to_be_bytes());
        group += 8 + usize::try_from(size).unwrap();
    }
    // The A672 stats slice begins with the five-byte container trailer.
    assert_eq!(group, 619);
    assert_eq!(
        &save[group..group + 5],
        &include_bytes!("fixtures/created-stats.bin")[..5]
    );
    Ok((save, defs))
}

/// Replays W814 and W907 against an eight-layer outfit including a schoolbag.
///
/// # Errors
///
/// Propagates fixture, inventory, projection and save errors.
///
/// # Panics
///
/// Fails if a displaced garment is lost, still worn or projected as a ninth layer.
#[test]
fn exclusive_wear() -> Result<(), Box<dyn std::error::Error>> {
    let (save, mut definitions) = starter()?;
    let mut inventory = Inventory::from_character(&save, &definitions)?;
    inventory.take(ItemId(704))?;
    for (id, kind, slot) in [
        (705, "Skirt_Long", "base:longskirt"),
        (706, "Shorts_LongDenim", "base:shortpants"),
        (707, "Hat_BucketHat", "base:hat"),
        (708, "Vest_DefaultTEXTURE_TINT", "base:tanktop"),
        (709, "Bag_Schoolbag", "base:back"),
    ] {
        let asset = if id == 709 { "Bag_SchoolBag" } else { kind };
        definitions
            .clothing
            .insert(kind.into(), (i16::try_from(id)?, asset.into(), slot.into()));
        inventory.insert(Clothing::loot(ItemId(id), kind, &definitions)?)?;
        if id != 705 {
            inventory.set_worn(ItemId(id), true)?;
        }
    }
    let actor = OnlineId(0);
    for (request, action, wear, remove) in [
        (
            include_bytes!("fixtures/equipment/wear-w814.bin"),
            2,
            705,
            706,
        ),
        (
            include_bytes!("fixtures/equipment/wear-w907.bin"),
            3,
            706,
            705,
        ),
    ] {
        let command = Wear::decode(request, actor)?;
        assert_eq!(command.action, ActionId(action));
        assert_eq!(command.item, ItemId(wear));
        assert!(inventory.worn(ItemId(remove)));
        assert!(inventory.can_wear(command.item));
        let mut staged = inventory.clone();
        assert!(staged.set_worn(command.item, true)?);
        assert!(inventory.worn(ItemId(remove)));
        inventory = Inventory::from_character(&staged.to_character()?, &definitions)?;
        assert_eq!(inventory.items().len(), 9);
        assert!(inventory.worn(command.item));
        assert!(inventory.get(ItemId(remove)).is_some());
        assert!(!inventory.worn(ItemId(remove)));
        let clothing = inventory.sync_clothing(actor)?;
        let Packet::Clothing { items, .. } = Packet::decode(&clothing, Source::Server)? else {
            panic!("expected clothing");
        };
        assert_eq!(items.len(), 8);
        assert_eq!(items[6].id, command.item);
        assert_eq!(items[7].id, ItemId(709));
        let visuals = inventory.sync_visuals(actor)?;
        assert_eq!(visuals[5], 8);
        assert_eq!(visuals.len(), 7 + 7 * 230 + 218);
        assert!(inventory.matches_worn_report(&visuals)?);
        coverage::record(request);
    }
    Ok(())
}

/// Returns the full observer introduction for `inventory`.
///
/// # Errors
///
/// Propagates invalid appearance or observer encoding.
fn introduction(inventory: &Inventory) -> Result<Vec<u8>, Error> {
    let appearance = inventory.appearance()?;
    RemotePlayer {
        online_id: OnlineId(4),
        bare_hands: BareHandsId(-6),
        position: [1200.5, 3400.25, 0.0],
        username: "Tester",
        hours_survived: 0.0,
        appearance: &appearance,
    }
    .encode()
}

/// Verifies that an authorized ID 122 removes one layer while preserving ownership and XP.
///
/// # Errors
///
/// Propagates invalid starter data, action, wear update or public projection.
///
/// # Panics
///
/// Fails on a wrong reference, item loss, altered source snapshot or stale observer visual.
#[test]
fn remove_and_restore() -> Result<(), Box<dyn std::error::Error>> {
    let (save, defs) = starter()?;
    let original = Inventory::from_character(&save, &defs)?;
    let mut staged = original.clone();
    let action = include_bytes!("fixtures/equipment/unequip.bin");
    let player = OnlineId(4);
    let id = Unequip::decode(action, player)?.item;
    assert_eq!(id, ItemId(700));
    assert!(staged.worn(id));
    assert!(!staged.can_wear(id));
    let belt = staged.get(id).unwrap();
    assert_eq!(belt.garment().location, "base:belt");
    assert_eq!(belt.garment().kind, "Base.Belt2");
    assert_eq!(belt.item().fields, &save[246..295]);
    assert!(staged.set_worn(id, false)?);
    assert!(!staged.set_worn(id, false)?);
    let persisted = staged.to_character()?;
    // The A672 equipment slice starts immediately after the byte count.
    assert_eq!(
        &save[3264..3277],
        &include_bytes!("fixtures/created-equipment.bin")[..13]
    );
    assert_eq!(&persisted[..3263], &save[..3263]);
    assert_eq!(persisted[3263], 4);
    assert_eq!(&persisted[3264..], &save[3277..]);
    let mut reload = Inventory::from_character(&persisted, &defs)?;
    assert_eq!(reload.items().len(), 5);
    assert_eq!(reload.worn_items().count(), 4);
    assert!(!reload.worn(id));
    assert!(reload.can_wear(id));
    assert_eq!(reload.get(id).unwrap().record(), &save[239..295]);
    let sync = reload.sync(player)?;
    let Packet::Clothing { actor, items } = Packet::decode(&sync, Source::Server)? else {
        panic!("wrong clothing update");
    };
    assert_eq!(actor, Actor::Online(player));
    assert_eq!(
        items.iter().map(|g| g.id.0).collect::<Vec<_>>(),
        [701, 702, 703, 704]
    );
    let visual = b"Base.Belt2";
    assert!(
        introduction(&original)?
            .windows(visual.len())
            .any(|p| p == visual)
    );
    assert!(
        !introduction(&reload)?
            .windows(visual.len())
            .any(|p| p == visual)
    );
    assert!(reload.set_worn(id, true)?);
    assert_eq!(reload.to_character()?, save);
    assert_eq!(original.to_character()?, save);
    assert_eq!(introduction(&reload)?, introduction(&original)?);
    coverage::record(action);
    Ok(())
}

/// Rebuilds the N14533 clothing envelope from eight separately stored clothing records.
///
/// # Errors
///
/// Propagates failure to construct, read or synchronize the anonymized garments.
///
/// # Panics
///
/// Fails if the encoded order, texture sentinels, color or identities differ.
#[test]
fn captured_clothing_update() -> Result<(), Box<dyn std::error::Error>> {
    let capture = include_bytes!("fixtures/equipment/clothing-remote.bin");
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    request.worn.clear();
    let mut defs = Definitions::default();
    defs.professions
        .insert(request.profession.to_owned(), Benefits::default());
    let mut inventory =
        Inventory::from_character(&initial(&request, [1.5, 2.5, 0.0], &defs)?, &defs)?;
    let names = [
        (20, 7),
        (20, 7),
        (24, 5),
        (5, 4),
        (26, 6),
        (10, 5),
        (17, 5),
        (18, 11),
    ];
    for (i, (kind_len, slot_len)) in names.into_iter().enumerate() {
        let ch = char::from(b'a' + u8::try_from(i)?).to_string();
        let kind = ch.repeat(kind_len);
        let location = format!("base:{}", ch.repeat(slot_len));
        defs.clothing.insert(
            kind.clone(),
            (i16::try_from(i)?, kind.clone(), location.clone()),
        );
        let mut one = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
        one.worn.truncate(1);
        let first = &mut one.worn[0];
        first.kind = &kind;
        first.location = &location;
        first.tint = [1.0; 4];
        first.base_texture = -1;
        first.texture_choice = -1;
        let mut save = initial(&one, [1.5, 2.5, 0.0], &defs)?;
        let id = ItemId(700 + i32::try_from(i)?);
        save[242..246].copy_from_slice(&id.0.to_be_bytes());
        let mut owner = Inventory::from_character(&save, &defs)?;
        inventory.insert(owner.take(id)?)?;
        inventory.set_worn(id, true)?;
    }
    assert_eq!(inventory.sync(OnlineId(4))?, capture.as_slice());
    coverage::record(capture);
    Ok(())
}

/// Moves a middle inventory record out and back while validating every remaining index.
///
/// # Errors
///
/// Propagates invalid starter records and unexpected failures to reload valid changes.
///
/// # Panics
///
/// Fails if a transfer duplicates or loses ownership, ignores a conflict or accepts bad records.
#[test]
fn transfer_and_corruption() -> Result<(), Error> {
    let (save, defs) = starter()?;
    let mut inventory = Inventory::from_character(&save, &defs)?;
    let id = ItemId(702);
    let item = inventory.take(id)?;
    assert!(inventory.get(id).is_none());
    assert!(!inventory.can_wear(id));
    assert!(inventory.take(id).is_err());
    assert!(inventory.set_worn(id, true).is_err());
    let mut owner = Inventory::from_character(&inventory.to_character()?, &defs)?;
    assert_eq!(
        owner.worn_items().map(Clothing::id).collect::<Vec<_>>(),
        [ItemId(700), ItemId(701), ItemId(703), ItemId(704)]
    );
    let record = item.record();
    for end in 0..record.len() {
        assert!(Clothing::from_record(&record[..end], &defs).is_err());
    }
    assert!(Clothing::from_record(&[record, &[0]].concat(), &defs).is_err());
    assert!(Clothing::from_record(&[0; 4097], &defs).is_err());
    owner.insert(Clothing::from_record(record, &defs)?)?;
    assert!(!owner.worn(id));
    assert!(owner.insert(item.clone()).is_err());
    assert!(owner.set_worn(id, true)?);
    let mut same_slot = record.to_vec();
    same_slot[3..7].copy_from_slice(&800_i32.to_be_bytes());
    owner.insert(Clothing::from_record(&same_slot, &defs)?)?;
    assert!(!owner.can_wear(ItemId(800)));
    assert!(owner.set_worn(ItemId(800), true).is_err());
    for n in 700..705 {
        assert!(owner.set_worn(ItemId(n), false)?);
    }
    let empty = Inventory::from_character(&owner.to_character()?, &defs)?;
    assert_eq!(empty.worn_items().count(), 0);
    assert_eq!(empty.sync(OnlineId(4)), Err(Error::Length));
    for offset in [3263, 3266, 3276] {
        let mut malformed = save.clone();
        malformed[offset] = 255;
        assert!(Inventory::from_character(&malformed, &defs).is_err());
    }
    let mut repeated = save;
    repeated[306..310].copy_from_slice(&700_i32.to_be_bytes());
    assert!(Inventory::from_character(&repeated, &defs).is_err());
    Ok(())
}
