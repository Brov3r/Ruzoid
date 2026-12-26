//! Inventory compare-and-swap, rollback and bounded world reload.
use super::*;
use crate::profiles::{Job, NewPlayer, initialize, save_position};

#[path = "inventory/cargo.rs"]
mod cargo_tests;
#[path = "inventory/stationary.rs"]
mod stationary_tests;

/// Returns a disposable character database, dictionary and a two-level bag
/// containing a single belt with a known identity.
///
/// # Errors
///
/// Propagates setup, record validation and inventory editing failures.
///
/// # Panics
///
/// Fails if the fixture no longer supplies a first garment.
fn packed_inventory() -> anyhow::Result<(Connection, Definitions, Inventory)> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
         INSERT INTO players VALUES(1,'First'),(2,'Second');",
    )?;
    initialize(&db)?;
    let (_, definitions) = crate::wardrobe::starter()?;
    let mut request = protocol::create::CreatePlayer::decode(include_bytes!(
        "../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    request.worn.truncate(1);
    let save = protocol::character::initial(&request, [100.5, 200.5, 1.0], &definitions)?;
    let mut inventory = Inventory::from_character(&save, &definitions)?;
    let belt = inventory.take(inventory.items()[0].id())?;
    let mut record = belt.record().to_vec();
    record[3..7].copy_from_slice(&3_i32.to_be_bytes());
    inventory.insert(Clothing::from_record(&record, &definitions)?)?;
    for id in [1, 2] {
        inventory.insert(Clothing::schoolbag(ItemId(id), &definitions)?)?;
    }
    inventory.move_to_bag(ItemId(2), ItemId(3))?;
    inventory.move_to_bag(ItemId(1), ItemId(2))?;
    Ok((db, definitions, inventory))
}

/// Returns a creation job for the synthetic `inventory` of `player`.
///
/// # Errors
///
/// Propagates a rejected save.
fn creation(player: PlayerId, inventory: &Inventory) -> anyhow::Result<Job> {
    Ok(Job {
        player,
        reset_id: 17,
        create: Some(NewPlayer::new(
            [100.5, 200.5, 1.0],
            inventory.to_character()?,
            inventory,
        )),
        result: tokio::sync::oneshot::channel().0,
    })
}

/// Checks dictionary-based outfit choice and the limits of dress exclusions.
///
/// # Errors
///
/// Propagates fixture, definition and garment errors.
///
/// # Panics
///
/// Fails on acceptance of a disguised incompatible layer or removal of a compatible layer.
#[test]
fn dress_exclusions() -> anyhow::Result<()> {
    let (_, definitions, mut inventory) = packed_inventory()?;
    let mut request = protocol::create::CreatePlayer::decode(include_bytes!(
        "../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    // Keep the supplied sock location. The server must see shorts plus a long skirt.
    request.worn[2].kind = "Shorts_LongDenim";
    assert!(protocol::character::initial(&request, [1.5, 1.5, 0.0], &definitions).is_err());
    for (id, kind) in [
        (4, "Trousers_DefaultTEXTURE_TINT"),
        (5, "Skirt_Long"),
        (6, "Shirt_FormalTINT"),
        (7, "Tshirt_PoloTINT"),
        (8, "Dress_Long"),
    ] {
        inventory.insert(Clothing::loot(ItemId(id), kind, &definitions)?)?;
        if id == 8 {
            assert_eq!(inventory.worn_items().count(), 4);
        }
        inventory.set_worn(ItemId(id), true)?;
    }
    assert_eq!(inventory.worn_items().count(), 2);
    assert!(inventory.worn(ItemId(7)) && inventory.worn(ItemId(8)));
    inventory.set_worn(ItemId(6), true)?;
    assert!(!inventory.worn(ItemId(8)));
    assert!(inventory.worn(ItemId(7)) && inventory.worn(ItemId(6)));
    Ok(())
}

/// Checks startup repair of legacy W conflicts and the next conditional save.
///
/// # Errors
///
/// Propagates fixture, inventory and SQLite failures.
///
/// # Panics
///
/// Fails if repair removes an item, changes unrelated bytes or breaks future saves.
#[test]
fn restore_exclusive_layers() -> anyhow::Result<()> {
    let (mut db, definitions, mut inventory) = packed_inventory()?;
    let owner = PlayerId(1);
    inventory.insert(Clothing::loot(ItemId(4), "Shorts_LongDenim", &definitions)?)?;
    inventory.insert(Clothing::loot(ItemId(5), "Skirt_Long", &definitions)?)?;
    inventory.set_worn(ItemId(4), true)?;
    let mut legacy = inventory.to_character()?;
    let shorts = b"\x01\x00\x0fbase:shortpants\x00\x01";
    let start = legacy
        .windows(shorts.len())
        .position(|pair| pair == shorts)
        .unwrap();
    legacy[start] = 2;
    let end = start + shorts.len();
    legacy.splice(end..end, *b"\x00\x0ebase:longskirt\x00\x02");
    assert!(Inventory::from_character(&legacy, &definitions).is_err());
    db.execute(
        "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
         VALUES(1,17,0,253,100.5,200.5,1,?1)",
        [&legacy],
    )?;
    restore_inventory(&db, 17, &definitions)?;
    inventory.set_worn(ItemId(4), false)?;
    inventory.set_worn(ItemId(5), true)?;
    let repaired = inventory.to_character()?;
    assert_eq!(load_character(&db, owner, 17)?.unwrap().bytes, repaired);
    restore_inventory(&db, 17, &definitions)?;
    inventory.set_worn(ItemId(5), false)?;
    let next = inventory.to_character()?;
    save_inventory(&mut db, owner, 17, &repaired, &next, None)?;
    assert_eq!(load_character(&db, owner, 17)?.unwrap().bytes, next);
    Ok(())
}

/// Returns one first-on-square placement preserving the entire `item` tree.
///
/// # Errors
///
/// Propagates incompatible placement or item encoding errors.
fn placement(item: &Clothing) -> anyhow::Result<FloorDrop> {
    let square = Square {
        x: 100,
        y: 200,
        z: 1,
    };
    Ok(FloorDrop {
        square,
        item: item.id(),
        record: item.record().to_vec(),
        body: floor_item(item.item(), square, 0, [0.5, 0.5, 0.0], 1.0)?,
    })
}

/// Rejects duplicate descendants at creation and after restoration.
///
/// # Errors
///
/// Propagates setup, legitimate reservations and SQLite failures.
///
/// # Panics
///
/// Fails on a partially reserved kit, committed duplicate or missed collision.
#[test]
fn schoolbag_descendants_are_reserved_with_the_owner() -> anyhow::Result<()> {
    let (db, definitions, inventory) = packed_inventory()?;
    let job = creation(PlayerId(1), &inventory)?;
    reserve(&db, 17, ItemId(3))?;
    assert!(job.execute(&db).is_err());
    assert!(load_character(&db, PlayerId(1), 17)?.is_none());
    reserve(&db, 17, ItemId(1))?;
    reserve(&db, 17, ItemId(2))?;
    restore_inventory(&db, 17, &definitions)?;
    job.execute(&db)?;
    for id in 1..=3 {
        assert!(reserve(&db, 17, ItemId(id)).is_err());
    }
    restore_inventory(&db, 17, &definitions)?;
    let mut other = inventory.clone();
    other.move_from_bag(ItemId(2), ItemId(3))?;
    other.take(ItemId(1))?;
    assert!(creation(PlayerId(2), &other)?.execute(&db).is_err());
    db.execute(
        "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
         VALUES(2,17,0,253,100.5,200.5,1,?1)",
        [other.to_character()?],
    )?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    assert!(reserve(&db, 17, ItemId(3)).is_err());
    Ok(())
}

/// Transfers an individual nested item, an inner bag or an entire tree atomically.
///
/// # Errors
///
/// Propagates setup, authorized transactions and restoration failures.
///
/// # Panics
///
/// Fails if a descendant is lost, duplicated, reordered or omitted at startup.
#[test]
fn schoolbag_transfers_survive_reload() -> anyhow::Result<()> {
    for id in 1..=3 {
        let (mut db, definitions, mut inventory) = packed_inventory()?;
        let owner = PlayerId(1);
        creation(owner, &inventory)?.execute(&db)?;
        let before = inventory.to_character()?;
        let item = if id == 1 {
            inventory.take(ItemId(id))?
        } else {
            inventory.take_from_bag(ItemId(id - 1), ItemId(id))?
        };
        let after = inventory.to_character()?;
        let drop = placement(&item)?;
        save_inventory(&mut db, owner, 17, &before, &after, Some(&drop))?;
        let mut drops = restore_inventory(&db, 17, &definitions)?;
        assert_eq!(drops.len(), 1);
        let (stored, restored) = drops.pop().unwrap();
        assert_eq!(restored.record(), item.record());
        assert_eq!(
            restored.ids().collect::<Vec<_>>(),
            (id..=3).map(ItemId).collect::<Vec<_>>()
        );
        for item in 1..=3 {
            assert!(reserve(&db, 17, ItemId(item)).is_err());
        }
        if id == 1 {
            inventory.insert(restored)?;
        } else {
            inventory.insert_into_bag(ItemId(id - 1), restored)?;
        }
        assert_eq!(inventory.to_character()?, before);
        pickup_inventory(&mut db, owner, 17, &after, &before, &stored)?;
        assert!(restore_inventory(&db, 17, &definitions)?.is_empty());
        assert_eq!(load_character(&db, owner, 17)?.unwrap().bytes, before);
    }
    Ok(())
}

/// Moves a worn or held subtree into a placed bag and retrieves it after reload.
///
/// # Errors
///
/// Propagates setup, valid transfers and restoration failures.
///
/// # Panics
///
/// Fails on lost descendants, stale equipment, changed placement or position loss.
#[test]
fn placed_bag_keeps_its_slot_and_latest_checkpoint() -> anyhow::Result<()> {
    for worn in [false, true] {
        let (mut db, definitions, mut inventory) = packed_inventory()?;
        let owner = PlayerId(1);
        let child = ItemId(2);
        inventory.move_from_bag(ItemId(1), child)?;
        let mut bag = inventory.take(ItemId(1))?;
        let moved = inventory.get(child).unwrap().clone();
        if worn {
            inventory.set_worn(child, true)?;
        } else {
            inventory.equip(child, protocol::equipment::Hand::Both)?;
        }
        creation(owner, &inventory)?.execute(&db)?;
        let before = inventory.to_character()?;
        let mut source = placement(&bag)?;
        let offset = [0.25, 0.75, 0.125];
        source.body = floor_item(bag.item(), source.square, 1, offset, 42.5)?;
        for (id, index) in [(4, 0), (1, 1), (5, 2)] {
            if id == 1 {
                source.insert(&db, 17)?;
            } else {
                let mut other = placement(&Clothing::schoolbag(ItemId(id), &definitions)?)?;
                reindex_floor(&mut other.body, index)?;
                other.insert(&db, 17)?;
            }
        }
        let position = [100.25, 200.75, 1.0];
        save_position(&db, owner, 17, position)?;
        inventory.clear_hands(child)?;
        inventory.set_worn(child, false)?;
        inventory.deposit_on_ground(&mut bag, child)?;
        let after = inventory.to_character()?;
        let full = source.with_contents(&bag)?;
        assert_eq!(
            full.body,
            floor_item(bag.item(), source.square, 1, offset, 42.5)?
        );
        replace_floor_bag(
            &mut db,
            owner,
            17,
            &before,
            &after,
            (&source, &full),
            &moved,
        )?;

        let stored = load_character(&db, owner, 17)?.unwrap();
        assert_eq!(stored.position, position);
        let mut restored = Inventory::from_character(&stored.bytes, &definitions)?;
        assert!(restored.items().is_empty());
        assert_eq!(restored.hand_ids(), [None, None]);
        let mut placements = restore_inventory(&db, 17, &definitions)?;
        assert_eq!(
            placements.iter().map(|(p, _)| p.item.0).collect::<Vec<_>>(),
            [4, 1, 5]
        );
        let (current, contents) = &mut placements[1];
        assert_eq!(current.body, full.body);
        assert_eq!(contents.record(), bag.record());
        restored.withdraw_from_ground(contents, child)?;
        let empty = current.with_contents(contents)?;
        assert_eq!(empty.body, source.body);
        replace_floor_bag(
            &mut db,
            owner,
            17,
            &after,
            &restored.to_character()?,
            (current, &empty),
            &moved,
        )?;
        let saved = load_character(&db, owner, 17)?.unwrap();
        assert_eq!(saved.position, position);
        let returned = Inventory::from_character(&saved.bytes, &definitions)?;
        assert_eq!(returned.get(child).unwrap().record(), moved.record());
        assert!(!returned.worn(child) && !returned.held(child));
        assert_eq!(
            restore_inventory(&db, 17, &definitions)?[1].0.body,
            source.body
        );
    }
    Ok(())
}

/// Rejects a stale withdrawal and rolls back a failed bag write after changing a character.
///
/// # Errors
///
/// Propagates setup, legitimate writes and inspection failures.
///
/// # Panics
///
/// Fails if two claims succeed, an old character overwrites a new one or the
/// injected SQLite error leaves either owner partially updated.
#[test]
fn placed_bag_competing_withdrawals_and_rollback() -> anyhow::Result<()> {
    let (mut db, definitions, mut inventory) = packed_inventory()?;
    let mut bag = inventory.take(ItemId(1))?;
    let source = placement(&bag)?;
    source.insert(&db, 17)?;
    let empty = inventory.to_character()?;
    for actor in [PlayerId(1), PlayerId(2)] {
        creation(actor, &inventory)?.execute(&db)?;
    }
    inventory.withdraw_from_ground(&mut bag, ItemId(2))?;
    let moved = inventory.get(ItemId(2)).unwrap();
    let full = inventory.to_character()?;
    let replacement = source.with_contents(&bag)?;
    let withdraw = |db: &mut Connection, actor| {
        replace_floor_bag(db, actor, 17, &empty, &full, (&source, &replacement), moved)
    };
    db.execute_batch(
        "CREATE TRIGGER blocked_bag BEFORE UPDATE ON floor_drops
         BEGIN SELECT RAISE(ABORT, 'injected floor failure'); END;",
    )?;
    let winner = PlayerId(1);
    let contender = PlayerId(2);
    assert!(
        withdraw(&mut db, winner)
            .unwrap_err()
            .to_string()
            .contains("injected floor failure")
    );
    assert_eq!(load_character(&db, winner, 17)?.unwrap().bytes, empty);
    assert_eq!(floor_drops(&db, 17)?[0].body, source.body);
    db.execute_batch("DROP TRIGGER blocked_bag")?;
    withdraw(&mut db, winner)?;
    assert!(withdraw(&mut db, winner).is_err());
    assert!(withdraw(&mut db, contender).is_err());
    assert_eq!(load_character(&db, winner, 17)?.unwrap().bytes, full);
    assert_eq!(load_character(&db, contender, 17)?.unwrap().bytes, empty);
    assert_eq!(
        restore_inventory(&db, 17, &definitions)?[0].0.body,
        replacement.body
    );
    Ok(())
}

/// Rejects incompatible floor caches, substituted children and changed placement metadata.
///
/// # Errors
///
/// Propagates setup and encoding errors outside deliberate mismatches.
///
/// # Panics
///
/// Fails if an invalid edit changes either the character or the floor cache.
#[test]
fn placed_bag_rejects_substitutions() -> anyhow::Result<()> {
    let (mut db, definitions, mut inventory) = packed_inventory()?;
    let mut bag = inventory.take(ItemId(1))?;
    let source = placement(&bag)?;
    source.insert(&db, 17)?;
    let owner = PlayerId(1);
    creation(owner, &inventory)?.execute(&db)?;
    let before = inventory.to_character()?;
    inventory.withdraw_from_ground(&mut bag, ItemId(2))?;
    let moved = inventory.get(ItemId(2)).unwrap();
    let belt = inventory.in_bag(ItemId(2), ItemId(3)).unwrap();
    assert!(source.with_contents(moved).is_err());
    assert!(placement(belt)?.with_contents(belt).is_err());
    let after = inventory.to_character()?;
    let apply = |db: &mut Connection, next: &[u8], target: &FloorDrop, child: &Clothing| {
        replace_floor_bag(db, owner, 17, &before, next, (&source, target), child)
    };
    let valid = source.with_contents(&bag)?;
    assert!(apply(&mut db, &after, &valid, belt).is_err());
    assert!(apply(&mut db, &before, &valid, moved).is_err());
    let mut enlarged = after.clone();
    enlarged.push(0);
    assert!(apply(&mut db, &enlarged, &valid, moved).is_err());
    let wrong = placement(&Clothing::schoolbag(ItemId(6), &definitions)?)?;
    assert!(apply(&mut db, &after, &wrong, moved).is_err());
    let normal = [0.5, 0.5, 0.0];
    for (x, index, offset, age) in [
        (101, 0, normal, 1.0),
        (100, 1, normal, 1.0),
        (100, 0, [0.25, 0.5, 0.0], 1.0),
        (100, 0, normal, 1.5),
    ] {
        let mut changed = source.with_contents(&bag)?;
        changed.square.x = x;
        changed.body = floor_item(bag.item(), changed.square, index, offset, age)?;
        changed.validate()?;
        assert!(apply(&mut db, &after, &changed, moved).is_err());
    }
    let mut damaged = source.with_contents(&bag)?;
    damaged.body.pop();
    assert!(damaged.with_contents(&bag).is_err());
    assert!(apply(&mut db, &after, &damaged, moved).is_err());
    assert_eq!(load_character(&db, owner, 17)?.unwrap().bytes, before);
    assert_eq!(floor_drops(&db, 17)?[0].body, source.body);
    Ok(())
}

/// Detects a duplicate between a floor bag's deepest child and a second backpack.
///
/// # Errors
///
/// Propagates setup, insertion and restoration failures outside the conflict.
///
/// # Panics
///
/// Fails if startup accepts the duplicate or mutates durable data while rejecting it.
#[test]
fn schoolbag_on_floor_conflicts_with_a_character_child() -> anyhow::Result<()> {
    let (db, definitions, mut inventory) = packed_inventory()?;
    populate(&db, placement(&inventory.items()[0])?)?;
    inventory.move_from_bag(ItemId(2), ItemId(3))?;
    inventory.take(ItemId(1))?;
    inventory.insert(Clothing::schoolbag(ItemId(4), &definitions)?)?;
    inventory.move_to_bag(ItemId(4), ItemId(3))?;
    creation(PlayerId(1), &inventory)?.execute(&db)?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    assert_eq!(floor_drops(&db, 17)?.len(), 1);
    assert_eq!(
        load_character(&db, PlayerId(1), 17)?.unwrap().bytes,
        inventory.to_character()?
    );
    Ok(())
}

/// Builds one synthetic instance with identity `id` at tile column `x`.
///
/// # Errors
///
/// Propagates invalid test placement or a protocol encoding failure.
fn entry(id: i32, x: i32) -> anyhow::Result<FloorDrop> {
    let square = Square { x, y: 200, z: 1 };
    let item = Item {
        id: ItemId(id),
        registry: 17,
        fields: &[0],
    };
    let body = floor_item(item, square, 2, [0.25, 0.5, 0.0], 1.5)?;
    let mut record = vec![0, 17, 0xff];
    record.extend(id.to_be_bytes());
    record.push(0);
    Ok(FloorDrop {
        item: item.id,
        square,
        record,
        body,
    })
}

/// Creates two accounts with identical inventory IDs and a separate world.
///
/// Returns the database, the save with one group, the save with no groups
/// and the instance removed by that transition.
///
/// # Errors
///
/// Propagates schema, setup or encoding failures.
fn store() -> anyhow::Result<(Connection, Vec<u8>, Vec<u8>, FloorDrop)> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
         CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
         INSERT INTO players VALUES(1,'First'),(2,'Second');",
    )?;
    initialize(&db)?;
    let drop = entry(700, 100)?;
    let mut prefix = vec![1, 1];
    prefix.resize(10, 0);
    for value in [100.5_f32, 200.5, 1.0] {
        prefix.extend(value.to_be_bytes());
    }
    prefix.extend([0, 0, 0, 5, 0, 1]);
    let mut next = prefix.clone();
    next.extend([0, 0, 0, 0, 0, 0, 50]);
    let mut before = prefix;
    before.extend([0, 1, 0, 0, 0, 1, 0, 0, 0, 8]);
    before.extend(&drop.record);
    before.extend([0, 0, 0, 0, 50]);
    for (id, reset) in [(1, 17), (2, 17), (1, 18)] {
        db.execute(
            "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
             VALUES(?1,?2,0,253,100.5,200.5,1,?3)",
            params![id, reset, before],
        )?;
    }
    Ok((db, before, next, drop))
}

/// Keeps the newest movement sample and rejects stale full snapshots.
///
/// # Errors
///
/// Propagates database operations outside deliberate conflicts.
///
/// # Panics
///
/// Fails on position loss, a stale write, a wrong owner or an altered drop.
#[test]
fn inventory_merges_only_position() -> anyhow::Result<()> {
    let (mut db, before, mut next, drop) = store()?;
    let owner = PlayerId(1);
    let current = [105.5, 111.0, -2.0];
    save_position(&db, owner, 17, current)?;
    save_inventory(&mut db, owner, 17, &before, &next, Some(&drop))?;
    next[10..22].copy_from_slice(current.map(f32::to_be_bytes).as_flattened());
    assert!(save_inventory(&mut db, owner, 17, &before, &before, None).is_err());
    let saved = load_character(&db, owner, 17)?.unwrap();
    assert_eq!(saved.bytes, next);
    assert_eq!(saved.position, current);
    assert_eq!(load_character(&db, owner, 18)?.unwrap().bytes, before);
    initialize(&db)?;
    let restored = floor_drops(&db, 17)?;
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].item, drop.item);
    assert_eq!(restored[0].square, drop.square);
    assert_eq!(restored[0].record, drop.record);
    assert_eq!(restored[0].body, drop.body);
    assert!(floor_drops(&db, 18)?.is_empty());
    let mut changed = next.clone();
    changed.push(42);
    save_inventory(&mut db, owner, 17, &next, &changed, None)?;
    assert_eq!(load_character(&db, owner, 17)?.unwrap().bytes, changed);
    Ok(())
}

/// Rolls back an inventory change on collision with another player's drop.
///
/// # Errors
///
/// Propagates setup, successful transfers and retrieval failures.
///
/// # Panics
///
/// Fails if the second copy is lost, duplicated on the floor or blocked in a different world.
#[test]
fn duplicate_world_instance_rolls_back() -> anyhow::Result<()> {
    let (mut db, before, next, drop) = store()?;
    save_inventory(&mut db, PlayerId(1), 17, &before, &next, Some(&drop))?;
    let elsewhere = entry(700, 102)?;
    assert!(save_inventory(&mut db, PlayerId(2), 17, &before, &next, Some(&elsewhere)).is_err());
    assert_eq!(load_character(&db, PlayerId(2), 17)?.unwrap().bytes, before);
    assert_eq!(floor_drops(&db, 17)?.len(), 1);
    save_inventory(&mut db, PlayerId(1), 18, &before, &next, Some(&elsewhere))?;
    assert_eq!(floor_drops(&db, 18)?[0].square, elsewhere.square);
    Ok(())
}

/// Populates a synthetic floor row for `drop` in `db` bypassing capacity checks.
///
/// # Errors
///
/// Propagates schema and insertion failures.
fn populate(db: &Connection, drop: FloorDrop) -> anyhow::Result<()> {
    db.prepare_cached(
        "INSERT INTO floor_drops(reset_id,item_id,x,y,z,record,body) VALUES(17,?1,?2,200,1,?3,?4)",
    )?
    .execute(params![drop.item.0, drop.square.x, drop.record, drop.body])?;
    Ok(())
}

/// Seeds two empty inventories and three ordered placements on one square.
///
/// Returns the database, empty save, save after claiming the middle item
/// and the exact middle placement. A fourth item occupies another square.
///
/// # Errors
///
/// Propagates incorrect fixture data, encoding errors and failed SQLite writes.
fn pickup_store() -> anyhow::Result<(Connection, Vec<u8>, Vec<u8>, FloorDrop)> {
    let (db, full, empty, mut target) = store()?;
    db.execute(
        "UPDATE characters SET character=?1 WHERE reset_id=17",
        [&empty],
    )?;
    for (id, x, index) in [(702, 100, 0), (700, 100, 1), (703, 101, 0), (701, 100, 2)] {
        let mut drop = entry(id, x)?;
        reindex_floor(&mut drop.body, index)?;
        populate(&db, drop)?;
    }
    reindex_floor(&mut target.body, 1)?;
    Ok((db, empty, full, target))
}

/// Checks a contested pickup, position preservation and square-local renumbering.
///
/// # Errors
///
/// Propagates setup, successful pickup and retrieval failures.
///
/// # Panics
///
/// Fails if two claims succeed, another location changes or reload order is wrong.
#[test]
fn pickup_claims_one_placement() -> anyhow::Result<()> {
    let (mut db, empty, full, target) = pickup_store()?;
    let winner = PlayerId(1);
    let contender = PlayerId(2);
    let position = [100.25, 201.0, 1.0];
    save_position(&db, winner, 17, position)?;
    pickup_inventory(&mut db, winner, 17, &empty, &full, &target)?;
    assert!(pickup_inventory(&mut db, contender, 17, &empty, &full, &target).is_err());
    assert_eq!(load_character(&db, contender, 17)?.unwrap().bytes, empty);
    let mut expected = full.clone();
    expected[10..22].copy_from_slice(position.map(f32::to_be_bytes).as_flattened());
    assert_eq!(load_character(&db, winner, 17)?.unwrap().bytes, expected);
    assert_eq!(load_character(&db, winner, 18)?.unwrap().bytes, full);
    let remaining = floor_drops(&db, 17)?;
    let order = remaining
        .iter()
        .map(|drop| Ok((drop.item.0, drop.index()?)))
        .collect::<anyhow::Result<Vec<_>>>()?;
    assert_eq!(order, [(702, 0), (703, 0), (701, 1)]);
    Ok(())
}

/// Requires stale placements and a failed reindex to leave both sides untouched.
///
/// # Errors
///
/// Propagates setup and retrieval failures.
///
/// # Panics
///
/// Fails if a stale claim commits or a failed update loses a floor item.
#[test]
fn pickup_rolls_back_after_delete() -> anyhow::Result<()> {
    let (mut db, empty, full, target) = pickup_store()?;
    let player = PlayerId(1);
    let stale = entry(700, 100)?;
    assert!(pickup_inventory(&mut db, player, 17, &empty, &full, &stale).is_err());
    assert!(pickup_inventory(&mut db, player, 17, &empty, &empty, &target).is_err());
    let mut forged = full.clone();
    forged.extend_from_slice(&target.record);
    assert!(pickup_inventory(&mut db, player, 17, &empty, &forged, &target).is_err());
    db.execute_batch(
        "CREATE TEMP TRIGGER reject_reindex BEFORE UPDATE OF body ON floor_drops
         BEGIN SELECT RAISE(ABORT, 'reindex failed'); END;",
    )?;
    let error = pickup_inventory(&mut db, player, 17, &empty, &full, &target).unwrap_err();
    assert!(error.to_string().contains("reindex failed"));
    assert_eq!(load_character(&db, player, 17)?.unwrap().bytes, empty);
    let unchanged = floor_drops(&db, 17)?;
    assert_eq!(unchanged.len(), 4);
    assert_eq!(unchanged[1].body, target.body);
    assert_eq!(unchanged[3].index()?, 2);
    Ok(())
}

/// Rebuilds the startup index for 1024 offline inventories and checks floor conflicts.
///
/// # Errors
///
/// Propagates synthetic inventory construction and database failures.
///
/// # Panics
///
/// Fails if a reservation is missing, two locations share an identity or a
/// cached placement has a stale index after successful restoration.
#[test]
fn restore_checks_offline_ownership_and_floor_order() -> anyhow::Result<()> {
    let mut db = Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL)")?;
    initialize(&db)?;
    let (_, definitions) = crate::wardrobe::starter()?;
    let request = protocol::create::CreatePlayer::decode(include_bytes!(
        "../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    let bytes = protocol::character::initial(&request, [100.5, 200.5, 1.0], &definitions)?;
    let original = Inventory::from_character(&bytes, &definitions)?;
    let mut empty = original.clone();
    for garment in original.items() {
        empty.take(garment.id())?;
    }
    let mut record = original.items()[0].record().to_vec();
    let tx = db.transaction()?;
    for id in 1_i32..=1024 {
        record[3..7].copy_from_slice(&id.to_be_bytes());
        let mut inventory = empty.clone();
        inventory.insert(Clothing::from_record(&record, &definitions)?)?;
        inventory.set_worn(ItemId(id), true)?;
        tx.execute("INSERT INTO players VALUES(?1,'Test')", [id])?;
        tx.execute(
            "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
             VALUES(?1,17,0,253,100.5,200.5,1,?2)",
            params![id, inventory.to_character()?],
        )?;
    }
    tx.commit()?;
    let square = Square {
        x: 100,
        y: 200,
        z: 1,
    };
    let placement = |mut record: Vec<u8>, id: i32, index| -> anyhow::Result<FloorDrop> {
        record[3..7].copy_from_slice(&id.to_be_bytes());
        let garment = Clothing::from_record(&record, &definitions)?;
        Ok(FloorDrop {
            square,
            item: garment.id(),
            body: floor_item(garment.item(), square, index, [0.5, 0.5, 0.0], 1.0)?,
            record,
        })
    };
    populate(&db, placement(record.clone(), 1025, 0)?)?;
    assert_eq!(restore_inventory(&db, 17, &definitions)?.len(), 1);
    let count: i32 = db.query_row("SELECT count(*) FROM temp.inventory_ids", [], |row| {
        row.get(0)
    })?;
    assert_eq!(count, 1025);
    populate(&db, placement(record.clone(), 1024, 1)?)?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    let stale = placement(record, 1026, 2)?;
    db.execute(
        "UPDATE floor_drops SET item_id=1026,record=?1,body=?2 WHERE item_id=1024",
        params![stale.record, stale.body],
    )?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    assert!(reserve(&db, 17, ItemId(1024)).is_err());
    Ok(())
}

/// Enforces world and per-tile caps during both live writes and restoration.
///
/// # Errors
///
/// Propagates setup and retrieval failures.
///
/// # Panics
///
/// Fails on a wrong threshold, hidden excess entry or lost inventory.
#[test]
fn capacity_limits_are_atomic() -> anyhow::Result<()> {
    for cap in [16, 4096] {
        let (mut db, before, next, drop) = store()?;
        for i in 0..cap {
            populate(&db, entry(1000 + i, if cap == 16 { 100 } else { 200 + i })?)?;
        }
        let restored = floor_drops(&db, 17)?;
        assert_eq!(restored.len(), usize::try_from(cap)?);
        assert!(save_inventory(&mut db, PlayerId(1), 17, &before, &next, Some(&drop)).is_err());
        assert_eq!(load_character(&db, PlayerId(1), 17)?.unwrap().bytes, before);
        populate(&db, drop)?;
        assert!(floor_drops(&db, 17).is_err());
    }
    Ok(())
}

/// Rejects invalid snapshots, forged identities and corrupted stored payloads.
///
/// # Errors
///
/// Propagates setup, legitimate writes and corruption injection failures.
///
/// # Panics
///
/// Fails if an invalid transfer or corrupted world entry is accepted.
#[test]
fn damaged_or_inconsistent_records_fail_closed() -> anyhow::Result<()> {
    let (mut db, before, next, mut drop) = store()?;
    for bad in [vec![1; 22], vec![1; 32769], vec![0; 28]] {
        assert!(save_inventory(&mut db, PlayerId(1), 17, &before, &bad, None).is_err());
    }
    assert!(save_inventory(&mut db, PlayerId(1), 17, &before, &before, Some(&drop)).is_err());
    drop.item = ItemId(900);
    assert!(save_inventory(&mut db, PlayerId(1), 17, &before, &next, Some(&drop)).is_err());
    assert!(floor_drops(&db, 17)?.is_empty());
    assert_eq!(load_character(&db, PlayerId(1), 17)?.unwrap().bytes, before);
    populate(&db, entry(900, 99)?)?;
    db.execute("UPDATE floor_drops SET x=100", [])?;
    assert!(floor_drops(&db, 17).is_err());
    db.execute_batch(
        "PRAGMA ignore_check_constraints=ON;
        UPDATE floor_drops SET x=99, body=zeroblob(4153);",
    )?;
    assert!(floor_drops(&db, 17).is_err());
    Ok(())
}
