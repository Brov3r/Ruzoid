//! Cold access, authorization and durable map loot without operator setup.

use super::*;

#[path = "appearances.rs"]
mod appearances;

/// One base wardrobe in the Build 42.23.0 address set.
const WARDROBE: StationKey = StationKey {
    square: Square {
        x: 10605,
        y: 9964,
        z: 1,
    },
    object: 1,
    index: 0,
};

/// Independent primary-player ID 134 request, derived from the source layout.
const OPEN: &[u8] = &[
    0x86, 0, 134, 0, 0, 4, 0, 0, 41, 109, 0, 0, 38, 236, 1, 0, 1, 0, 0,
];

/// Opens an isolated world with the production registry and a one-item wardrobe.
///
/// # Errors
///
/// Propagates fixture, definition, admission and storage failures.
///
/// # Panics
///
/// Fails if no single-item roll is possible or actor membership is missing.
fn populated() -> anyhow::Result<(Scene, Viewer)> {
    let mut scene = Scene::new()?;
    scene.definitions = crate::wardrobe::dictionary()?.1;
    let request = CreatePlayer::decode(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/create-player.bin"
    )))?;
    let bytes = character::initial(&request, POSITION, &scene.definitions)?;
    let inventory = Inventory::from_character(&bytes, &scene.definitions)?;
    let member = scene.hub.members.get_mut(&OWNER).unwrap();
    member.inventory = Some((PlayerId(1), inventory));
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1",
        [bytes],
    )?;
    crate::bootstrap::restore(&scene.db)?;
    let seed = (0_i64..128)
        .map(|i| (i << 32) + 17)
        .find(|seed| {
            world::loot::roll(
                seed.cast_unsigned(),
                [10605, 9964, 1],
                1,
                0,
                world::loot::Profile::Wardrobe,
                25,
            )
            .len()
                == 1
        })
        .unwrap();
    scene.db.execute("UPDATE world_state SET seed=?1", [seed])?;
    let peer = second(&mut scene, PEER)?;
    for member in scene.hub.members.values_mut() {
        member.position = [10605.5, 9964.5, 1.0];
    }
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|n| TIMELINE.with_borrow_mut(|v| v.push(n)));
    Ok((scene, peer))
}

/// Executes exactly one shared request in `scene` and polls its result.
///
/// # Errors
///
/// Propagates channel errors.
///
/// # Panics
///
/// Fails on duplicate jobs or an unexpected database operation.
fn resolve(scene: &mut Scene) -> anyhow::Result<()> {
    let (jobs, mut rx) = mpsc::channel(2);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    let Work::Explore(job) = rx.try_recv()? else {
        panic!("missing exploration")
    };
    job.run(&mut scene.db, &scene.definitions);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(rx.is_empty() && scene.hub.items.opening.is_empty());
    Ok(())
}

/// A nearby player across a wall cannot start a disclosure or finish a withdrawal.
///
/// # Errors
///
/// Propagates setup, request, worker, database and delivery errors.
///
/// # Panics
///
/// Fails if a blocked request fires an event, queues a job, discloses a slot
/// or changes the stored inventory after the actor moves behind the wall.
#[test]
fn stationary_wall_rechecked_before_submission() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let behind = [10605.5, 9965.5, 1.0];
    let (jobs, rx) = mpsc::channel(1);
    scene.hub.members.get_mut(&OWNER).unwrap().position = behind;
    scene.hub.dispatch(OWNER, OPEN)?;
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(rx.is_empty() && scene.hub.items.opening.is_empty());
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));

    scene.hub.members.get_mut(&OWNER).unwrap().position = [10605.5, 9963.5, 1.0];
    scene.hub.visible_floor(OWNER, Some(behind));
    resolve(&mut scene)?;
    assert_eq!(drain(&mut scene.viewer, &mut transport()?)?.len(), 1);
    let slot = profiles::discover(&mut scene.db, 17, target(WARDROBE), &scene.definitions)?;
    let item = slot.contents[0].id();
    let claim = request(1, item, Location::Stationary(WARDROBE), Root);
    scene.hub.dispatch(OWNER, &claim)?;
    scene.hub.members.get_mut(&OWNER).unwrap().position = behind;
    scene.expire(&jobs);
    assert!(rx.is_empty() && scene.hub.items.pending.is_empty());
    let replies = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[1].1, reject_transfer(ActionId(1))?);
    let saved = profiles::discover(&mut scene.db, 17, slot.target, &scene.definitions)?;
    assert_eq!(saved.contents[0].id(), item);
    assert!(scene.saved()?.get(item).is_none());
    Ok(())
}

/// A pre-expansion drop can still be claimed before using its new storage slot.
///
/// # Errors
///
/// Propagates fixture, placement, world restart, transfer and delivery errors.
///
/// # Panics
///
/// Fails on early disclosure, hidden or duplicated inventory, an inferred loot
/// roll, a public snapshot or a changed item after the server reloads.
#[test]
fn unstocked_map_storage_preserves_legacy_floor() -> anyhow::Result<()> {
    let (mut scene, mut peer) = populated()?;
    let square = Square {
        x: 10609,
        y: 9953,
        z: 1,
    };
    let key = StationKey {
        square,
        object: 2,
        index: 0,
    };
    let open = [
        0x86, 0, 134, 0, 0, 4, 0, 0, 41, 113, 0, 0, 38, 225, 1, 0, 2, 0, 0,
    ];
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10609.5, 9953.5, 1.0];
    // Choose a seed that would stock an ordinary profile 6 container.
    let seed = (0_i64..128)
        .map(|i| (i << 32) + 17)
        .find(|seed| {
            !world::loot::roll_with_supplies(
                seed.cast_unsigned(),
                [10609, 9953, 1],
                2,
                0,
                world::loot::Profile::Storage,
                10,
                scene.definitions.plain.keys(),
            )
            .is_empty()
        })
        .unwrap();
    scene.db.execute("UPDATE world_state SET seed=?1", [seed])?;
    let id = ItemId(71004);
    let garment = Clothing::loot(id, "Belt2", &scene.definitions)?;
    let body = floor_item(garment.item(), square, 0, [0.5, 0.5, 0.0], 1.0)?;
    scene.db.execute("INSERT INTO floor_drops(reset_id,item_id,x,y,z,record,body) VALUES(17,?1,10609,9953,1,?2,?3)",
        rusqlite::params![id.0,garment.record(),body])?;
    scene.hub.restore(profiles::restore_inventory(
        &scene.db,
        17,
        &scene.definitions,
    )?);
    scene.hub.visible_floor(OWNER, None);
    let (jobs, rx) = mpsc::channel(1);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(rx.is_empty());
    assert!(scene.hub.dispatch(OWNER, &open).is_err());
    assert!(profiles::discover(&mut scene.db, 17, target(key), &scene.definitions).is_err());
    assert!(scene.hub.items.opening.is_empty());
    let mut wire = transport()?;
    assert_eq!(drain(&mut scene.viewer, &mut wire)?, [(1, body)]);
    scene
        .hub
        .dispatch(OWNER, &request(1, id, Floor(square), Root))?;
    scene.commit()?;
    drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(scene.saved()?.get(id).unwrap().record(), garment.record());
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    scene.hub.dispatch(OWNER, &open)?;
    scene.hub.dispatch(OWNER, &open)?;
    resolve(&mut scene)?;
    let empty = Packet::Add {
        target: target(key),
        groups: Vec::new(),
    }
    .encode()?;
    assert_eq!(drain(&mut scene.viewer, &mut wire)?, [(1, empty)]);
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    let location = Location::Stationary(key);
    scene.hub.dispatch(OWNER, &request(2, id, Root, location))?;
    scene.commit()?;
    assert!(scene.saved()?.get(id).is_none());
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    let saved = profiles::discover(&mut scene.db, 17, target(key), &scene.definitions)?;
    assert_eq!(saved.contents.len(), 1);
    assert_eq!(saved.contents[0].record(), garment.record());
    scene.hub.dispatch(OWNER, &request(3, id, location, Root))?;
    scene.commit()?;
    assert_eq!(scene.saved()?.get(id).unwrap().record(), garment.record());
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert!(
        profiles::discover(&mut scene.db, 17, target(key), &scene.definitions)?
            .contents
            .is_empty()
    );
    Ok(())
}

/// A former local extension keeps its own capacity and inventory after mapping.
///
/// # Errors
///
/// Propagates fixture, insertion, inventory restart and snapshot errors.
///
/// # Panics
///
/// Fails if the slot is published twice, resized or stocked again on restart.
#[test]
fn unstocked_map_storage_preserves_manual_slot() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let address = Container::Object {
        square: [10609, 9953, 1],
        object: 2,
        index: 0,
    };
    let garment = Clothing::loot(ItemId(71004), "Belt2", &scene.definitions)?;
    scene.db.execute(
        "INSERT INTO stationary_containers(reset_id,x,y,z,object_index,container_index,capacity,initialized)
         VALUES(17,10609,9953,1,2,0,1,1)", [],
    )?;
    scene.db.execute(
        "INSERT INTO stationary_items(reset_id,x,y,z,object_index,container_index,item_id,record)
         VALUES(17,10609,9953,1,2,0,71004,?1)",
        [garment.record()],
    )?;
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert!(profiles::stationary_containers(&scene.db, 17, &scene.definitions)?.is_empty());
    let saved = profiles::discover(&mut scene.db, 17, address, &scene.definitions)?;
    assert_eq!(saved.capacity, 1);
    assert_eq!(saved.contents.len(), 1);
    assert_eq!(saved.contents[0].record(), garment.record());
    Ok(())
}

/// A fireplace retains the old address while independent shelves start empty.
///
/// # Errors
///
/// Propagates fixture, definition, database, startup and discovery errors.
///
/// # Panics
///
/// Fails if loading an earlier save resizes the slot, changes an ID or
/// creates a second copy of the item in the newly identified shelves.
#[test]
fn unstocked_map_storage_preserves_fireplace_contents() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let square = [10750, 9919, 0];
    let target = |object| Container::Object {
        square,
        object,
        index: 0,
    };
    let (slot, eligible) = world::storage::lookup_with_policy(square, 2, 0).unwrap();
    assert_eq!((slot.capacity, eligible), (20, false));
    let garment = Clothing::loot(ItemId(71005), "Belt2", &scene.definitions)?;
    scene.db.execute(
        "INSERT INTO stationary_containers(reset_id,x,y,z,object_index,container_index,capacity,initialized)
         VALUES(17,10750,9919,0,2,0,10,1)", [],
    )?;
    scene.db.execute(
        "INSERT INTO stationary_items(reset_id,x,y,z,object_index,container_index,item_id,record)
         VALUES(17,10750,9919,0,2,0,71005,?1)",
        [garment.record()],
    )?;
    for _ in 0..2 {
        profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
        let saved = profiles::discover(&mut scene.db, 17, target(2), &scene.definitions)?;
        assert_eq!(saved.capacity, 10);
        assert_eq!(saved.contents.len(), 1);
        assert_eq!(saved.contents[0].record(), garment.record());
        let shelves = profiles::discover(&mut scene.db, 17, target(3), &scene.definitions)?;
        assert_eq!(shelves.capacity, 10);
        assert!(shelves.contents.is_empty());
    }
    Ok(())
}

/// Passive map objects neither mint items nor expose old manual registrations.
///
/// # Errors
///
/// Propagates fixture, item, database, startup and saved record query errors.
///
/// # Panics
///
/// Fails if a passive link, owner or untyped declaration becomes general
/// storage or a previously held ID is lost or reissued during restoration.
#[test]
fn unstocked_map_storage_reserves_passive_declarations() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    for fields in [
        ["32", "9439", "0", "1", "0", "8"],
        ["38", "9356", "0", "2", "1", "8"],
        ["755", "11622", "0", "1", "0", "8"],
        ["15051", "429", "0", "1", "0", "8"],
    ] {
        assert!(profiles::register_station(&scene.db, 17, &fields).is_err());
    }
    let garment = Clothing::loot(ItemId(71006), "Belt2", &scene.definitions)?;
    scene.db.execute(
        "INSERT INTO stationary_containers(reset_id,x,y,z,object_index,container_index,capacity,initialized,initial_item)
         VALUES(17,32,9439,0,1,0,8,1,NULL),(17,755,11622,0,1,0,8,0,'Base.Bag_Schoolbag')", [],
    )?;
    scene.db.execute(
        "INSERT INTO stationary_items(reset_id,x,y,z,object_index,container_index,item_id,record)
         VALUES(17,32,9439,0,1,0,71006,?1)",
        [garment.record()],
    )?;
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert!(profiles::stationary_containers(&scene.db, 17, &scene.definitions)?.is_empty());
    let owner = Container::Object {
        square: [32, 9439, 0],
        object: 1,
        index: 0,
    };
    assert!(profiles::discover(&mut scene.db, 17, owner, &scene.definitions).is_err());
    let count: i64 = scene.db.query_row(
        "SELECT count(*) FROM stationary_items WHERE reset_id=17",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(count, 1);
    let saved: Vec<u8> = scene.db.query_row(
        "SELECT record FROM stationary_items JOIN temp.inventory_ids USING(reset_id,item_id)
         WHERE reset_id=17 AND item_id=71006",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(saved, garment.record());
    Ok(())
}

/// A supported elevated object can be the first object on its floor.
///
/// # Errors
///
/// Propagates setup, action, storage, serialization and delivery errors.
///
/// # Panics
///
/// Fails if a zero object index is rejected, remapped or given automatic loot.
#[test]
fn unstocked_map_storage_accepts_zero_ordinal() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let target = Container::Object {
        square: [8123, 11588, 1],
        object: 0,
        index: 0,
    };
    scene.hub.members.get_mut(&OWNER).unwrap().position = [8123.5, 11588.5, 1.0];
    let mut request = OPEN.to_vec();
    request[6..10].copy_from_slice(&8123_i32.to_be_bytes());
    request[10..14].copy_from_slice(&11588_i32.to_be_bytes());
    request[16] = 0;
    scene.hub.dispatch(OWNER, &request)?;
    resolve(&mut scene)?;
    let empty = Packet::Add {
        target,
        groups: Vec::new(),
    }
    .encode()?;
    assert_eq!(drain(&mut scene.viewer, &mut transport()?)?, [(1, empty)]);
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    let saved = profiles::discover(&mut scene.db, 17, target, &scene.definitions)?;
    assert_eq!(saved.target, target);
    assert!(saved.contents.is_empty());
    Ok(())
}

/// Checks rack acceptance against the independent catalog and tag declarations.
///
/// # Errors
///
/// Propagates catalog input, SQL, registration and item construction failures.
///
/// # Panics
///
/// Fails if a supported non-garment gains the rack tag or an article's
/// wearable location starts disagreeing with its actual ItemType.
#[test]
fn clothing_rack_catalog_contract() -> anyhow::Result<()> {
    let catalog = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("catalog.tsv"),
    )?;
    let mut types = std::collections::HashMap::new();
    let db = rusqlite::Connection::open_in_memory()?;
    let mut query = db.prepare(
        "SELECT json_extract(?1,'$.ItemType'),EXISTS(
        SELECT 1 FROM json_each(?1,'$.Tags') WHERE lower(value)='base:fitsclothingrack')",
    )?;
    for line in catalog.lines().filter_map(|s| s.strip_prefix("item\t")) {
        let mut fields = line.splitn(3, '\t');
        let key = fields.next().unwrap();
        let json = fields.nth(1).unwrap();
        let (kind, tag): (String, bool) =
            query.query_row([json], |r| Ok((r.get(0)?, r.get(1)?)))?;
        assert!(!tag, "review rack tag on {key}");
        types.insert(key, kind);
    }
    assert_eq!(types.len(), 5093);
    let defs = &crate::test_registry::registry().definitions;
    let rack = profiles::Stationary {
        target: Container::Object {
            square: [10628, 9911, 0],
            object: 2,
            index: 0,
        },
        capacity: 16,
        contents: Vec::new(),
    };
    let mut clothing = 0;
    for key in defs.clothing.keys().chain(defs.plain.keys()) {
        if matches!(key.as_str(), "Moveable" | "AlarmClock2") {
            continue;
        }
        let item = Clothing::loot(FIRST, key, defs)?;
        let actual = types[item.garment().kind] == "base:clothing";
        assert_eq!(rack.accepts(&item), actual, "{key}");
        clothing += usize::from(actual);
    }
    assert_eq!(clothing, 43);
    Ok(())
}

/// A physical rack rejects an owned schoolbag before policy but takes a garment.
///
/// # Errors
///
/// Propagates fixture, request, database and delivery errors.
///
/// # Panics
///
/// Fails if a bag enters the rack, if policy runs for a forbidden item or
/// if a valid garment cannot be deposited and retrieved after that refusal.
#[test]
fn clothing_rack_transfer_is_checked_before_policy() -> anyhow::Result<()> {
    let mut scene = issued()?;
    crate::bootstrap::restore(&scene.db)?;
    scene.db.execute("UPDATE world_state SET seed=17", [])?;
    let rack = StationKey {
        square: Square {
            x: 10604,
            y: 10382,
            z: 0,
        },
        object: 2,
        index: 0,
    };
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10604.5, 10382.5, 0.0];
    let mut open = REQUEST.to_vec();
    open[6..10].copy_from_slice(&rack.square.x.to_be_bytes());
    open[10..14].copy_from_slice(&rack.square.y.to_be_bytes());
    scene.hub.dispatch(OWNER, &open)?;
    resolve(&mut scene)?;
    let mut wire = transport()?;
    assert_eq!(drain(&mut scene.viewer, &mut wire)?.len(), 1);
    TIMELINE.with_borrow_mut(Vec::clear);
    let endpoint = Location::Stationary(rack);
    let invalid = request(1, FIRST, Root, endpoint);
    assert!(scene.hub.dispatch(OWNER, &invalid).is_err());
    // The game loop owns the correlated refusal after dispatch fails.
    scene.hub.decline_request(OWNER, &invalid);
    assert!(scene.hub.items.pending.is_empty());
    assert!(scene.saved()?.get(FIRST).unwrap().is_bag());
    assert!(scene.hub.items.stations[&rack].state.contents.is_empty());
    TIMELINE.with_borrow(|events| assert!(events.is_empty()));
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, reject_transfer(ActionId(1))?.to_vec())]
    );
    let belt = scene.item;
    scene
        .hub
        .dispatch(OWNER, &request(2, belt, Root, endpoint))?;
    scene.commit()?;
    let at_rack = profiles::discover(&mut scene.db, 17, target(rack), &scene.definitions)?;
    assert_eq!(at_rack.contents.len(), 1);
    assert_eq!(at_rack.contents[0].id(), belt);
    assert!(scene.saved()?.get(belt).is_none());
    scene
        .hub
        .dispatch(OWNER, &request(3, belt, endpoint, Root))?;
    scene.commit()?;
    assert!(scene.saved()?.get(belt).is_some());
    assert!(
        profiles::discover(&mut scene.db, 17, target(rack), &scene.definitions)?
            .contents
            .is_empty()
    );
    Ok(())
}

/// Checks worker-side direct deposits and withdrawal of incompatible legacy contents.
///
/// # Errors
///
/// Propagates database, fixture, restoration and direct transfer errors.
///
/// # Panics
///
/// Fails on an unauthorized direct move, stale ownership, lost schoolbag
/// or failure to recover a schoolbag placed before rack restrictions.
#[test]
fn clothing_rack_worker_preserves_incompatible_legacy_items() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let a = Container::Object {
        square: [10604, 10382, 0],
        object: 2,
        index: 0,
    };
    let b = Container::Object {
        square: [10609, 9953, 1],
        object: 2,
        index: 0,
    };
    scene.db.execute(
        "INSERT INTO stationary_containers(reset_id,x,y,z,object_index,container_index,capacity,initialized)
         VALUES(17,10604,10382,0,2,0,16,1)", [],
    )?;
    let bag = Clothing::schoolbag(ItemId(71234), &scene.definitions)?;
    scene.db.execute(
        "INSERT INTO stationary_items(reset_id,x,y,z,object_index,container_index,item_id,record)
         VALUES(17,10604,10382,0,2,0,71234,?1)",
        [bag.record()],
    )?;
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    let rack = profiles::discover(&mut scene.db, 17, a, &scene.definitions)?;
    let other = profiles::discover(&mut scene.db, 17, b, &scene.definitions)?;
    rack.send_to(&mut scene.db, 17, &bag, &other)?;
    let rack = profiles::discover(&mut scene.db, 17, a, &scene.definitions)?;
    let other = profiles::discover(&mut scene.db, 17, b, &scene.definitions)?;
    assert!(other.send_to(&mut scene.db, 17, &bag, &rack).is_err());
    assert!(
        profiles::discover(&mut scene.db, 17, a, &scene.definitions)?
            .contents
            .is_empty()
    );
    let saved = profiles::discover(&mut scene.db, 17, b, &scene.definitions)?;
    assert_eq!(saved.contents.len(), 1);
    assert_eq!(saved.contents[0].record(), bag.record());
    Ok(())
}

/// Two object ordinals on one appliance square have separate private views.
///
/// # Errors
///
/// Propagates fixture, request, database and delivery errors.
///
/// # Panics
///
/// Fails on a shared cache entry, inferred loot, duplicate authorization,
/// a forged ordinal or disclosure to an observer who did not open either slot.
#[test]
fn unstocked_map_storage_two_ordinals() -> anyhow::Result<()> {
    let (mut scene, mut peer) = populated()?;
    let mut wire = transport()?;
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10609.5, 9964.5, 0.0];
    scene.hub.members.get_mut(&PEER).unwrap().position = [10609.5, 9964.5, 0.0];
    let mut query = [
        0x86, 0, 134, 0, 0, 4, 0, 0, 41, 113, 0, 0, 38, 236, 0, 0, 1, 0, 0,
    ];
    assert!(scene.hub.dispatch(OWNER, &query).is_err());
    for (object, capacity) in [(2, 16), (3, 5)] {
        query[16] = object;
        let address = Container::Object {
            square: [10609, 9964, 0],
            object: i16::from(object),
            index: 0,
        };
        scene.hub.dispatch(OWNER, &query)?;
        resolve(&mut scene)?;
        let empty = Packet::Add {
            target: address,
            groups: Vec::new(),
        }
        .encode()?;
        assert_eq!(drain(&mut scene.viewer, &mut wire)?, [(1, empty)]);
        let slot = profiles::discover(&mut scene.db, 17, address, &scene.definitions)?;
        assert_eq!(slot.capacity, capacity);
        assert!(slot.contents.is_empty());
        scene.hub.dispatch(OWNER, &query)?;
        assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    }
    assert_eq!(scene.hub.items.stations.len(), 2);
    TIMELINE.with_borrow(|events| assert_eq!(events.len(), 2));
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    Ok(())
}

/// Two explorers share a single roll and the winner keeps the only item after reload.
///
/// # Errors
///
/// Propagates generation, transport, inventory and database errors.
///
/// # Panics
///
/// Fails on early disclosure, duplicate IDs, reroll or an unreleased view.
#[test]
fn stationary_automatic_loot() -> anyhow::Result<()> {
    let (mut scene, mut peer) = populated()?;
    assert!(
        profiles::register_station(&scene.db, 17, &["10605", "9964", "1", "1", "0", "32"]).is_err()
    );
    for id in [OWNER, PEER] {
        scene.hub.dispatch(id, OPEN)?;
        scene.hub.dispatch(id, OPEN)?;
    }
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    resolve(&mut scene)?;
    let loaded = profiles::discover(&mut scene.db, 17, target(WARDROBE), &scene.definitions)?;
    let [single] = loaded.contents.as_slice() else {
        panic!("incorrect roll")
    };
    let packet = Packet::Add {
        target: loaded.target,
        groups: vec![Group {
            item: single.item(),
            second: None,
        }],
    }
    .encode()?;
    for viewer in [&mut scene.viewer, &mut peer] {
        assert_eq!(drain(viewer, &mut transport()?)?, [(1, packet.clone())]);
    }
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [OWNER, PEER].map(|session| Notice::Applied(Event {
                session,
                action: Action::ContainerContents(WARDROBE)
            }))
        )
    });
    let claim = request(1, single.id(), Location::Stationary(WARDROBE), Root);
    scene.hub.dispatch(OWNER, &claim)?;
    assert!(scene.hub.dispatch(PEER, &claim).is_err());
    scene.commit()?;
    scene.hub.leave(OWNER);
    scene.hub.leave(PEER);
    assert!(scene.hub.items.stations.is_empty() && scene.hub.items.visits.is_empty());
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert!(profiles::stationary_containers(&scene.db, 17, &scene.definitions)?.is_empty());
    assert!(
        profiles::discover(&mut scene.db, 17, loaded.target, &scene.definitions)?
            .contents
            .is_empty()
    );
    assert!(scene.saved()?.get(single.id()).is_some());
    Ok(())
}

/// Follows a dictionary sheet through discovery, claim, reload and redeposit.
///
/// # Errors
///
/// Propagates setup, delivery, transaction and restoration errors.
///
/// # Panics
///
/// Fails on a shifted dictionary ID, reroll, early ownership or duplicated claim.
#[test]
fn stationary_catalog_sheet() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let registry = crate::test_registry::registry();
    let definitions = &registry.definitions;
    let seed = (0_i64..8192)
        .map(|i| (i << 32) + 17)
        .find(|seed| {
            world::loot::roll_with_supplies(
                seed.cast_unsigned(),
                [10605, 9964, 1],
                1,
                0,
                world::loot::Profile::Wardrobe,
                25,
                definitions.plain.keys(),
            ) == ["Sheet"]
        })
        .unwrap();
    scene.db.execute("UPDATE world_state SET seed=?1", [seed])?;
    // The local Scene helper also checks saves against a minimal dictionary.
    scene.definitions.register_plain("Sheet", 3898, 1000)?;
    scene.hub.dispatch(OWNER, OPEN)?;
    let (jobs, mut rx) = mpsc::channel(1);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    let Work::Explore(job) = rx.try_recv()? else {
        panic!("expected exploration")
    };
    job.run(&mut scene.db, definitions);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    let packets = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(packets.len(), 1);
    let Packet::Add {
        target: address,
        groups,
    } = Packet::decode(&packets[0].1, Source::Server)?
    else {
        panic!("missing catalog item")
    };
    assert_eq!(address, target(WARDROBE));
    assert_eq!(groups.len(), 1);
    let item = groups[0].item;
    assert_eq!(item.registry, 3898);
    assert_eq!(registry.dictionary().items[3898], "Sheet");
    let station = Location::Stationary(WARDROBE);
    let claim = request(1, item.id, station, Root);
    scene.hub.dispatch(OWNER, &claim)?;
    assert!(scene.saved()?.get(item.id).is_none());
    scene.commit()?;
    assert!(scene.hub.dispatch(OWNER, &claim).is_err());
    let pulled = scene.saved()?;
    assert_eq!(pulled.get(item.id).unwrap().garment().kind, "Base.Sheet");
    assert!(!pulled.can_wear(item.id));
    profiles::restore_inventory(&scene.db, 17, definitions)?;
    assert!(
        profiles::discover(&mut scene.db, 17, address, definitions)?
            .contents
            .is_empty()
    );
    scene
        .hub
        .dispatch(OWNER, &request(2, item.id, Root, station))?;
    scene.commit()?;
    assert!(scene.saved()?.get(item.id).is_none());
    scene.hub.leave(OWNER);
    profiles::restore_inventory(&scene.db, 17, definitions)?;
    let loaded = profiles::discover(&mut scene.db, 17, address, definitions)?;
    assert_eq!(loaded.contents.len(), 1);
    assert_eq!(
        loaded.contents[0].record(),
        pulled.get(item.id).unwrap().record()
    );
    Ok(())
}

/// A failed insert leaves no flag or identity and retries are safe.
///
/// # Errors
///
/// Propagates setup, delivery and database errors.
///
/// # Panics
///
/// Fails on a leaked reservation, disclosure or incorrect outcome.
#[test]
fn stationary_automatic_rollback() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let counts = |db: &Connection| {
        db.query_row("SELECT (SELECT count(*) FROM temp.inventory_ids),(SELECT count(*) FROM stationary_containers)",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?)))
    };
    let before = counts(&scene.db)?;
    scene.db.execute_batch("CREATE TRIGGER broken BEFORE INSERT ON stationary_items BEGIN SELECT RAISE(ABORT,'write failure'); END;")?;
    scene.hub.dispatch(OWNER, OPEN)?;
    resolve(&mut scene)?;
    assert_eq!(counts(&scene.db)?, before);
    assert!(scene.hub.items.stations.is_empty());
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [Notice::Rejected(Event {
                session: OWNER,
                action: Action::ContainerContents(WARDROBE)
            })]
        )
    });
    scene.db.execute_batch("DROP TRIGGER broken;")?;
    scene.hub.dispatch(OWNER, OPEN)?;
    resolve(&mut scene)?;
    assert_eq!(counts(&scene.db)?, (before.0 + 1, 1));
    assert!(profiles::discover(&mut scene.db, 18, target(WARDROBE), &scene.definitions).is_err());
    Ok(())
}

/// Policy, forged slots, lost range and stale generations cannot authorize views.
///
/// # Errors
///
/// Propagates setup, request and worker errors.
///
/// # Panics
///
/// Fails if a denied or stale actor receives ownership or contents.
#[test]
fn stationary_automatic_authority() -> anyhow::Result<()> {
    let (mut scene, mut peer) = populated()?;
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |event, _| {
            if event.session == PEER {
                Decision::Cancel
            } else {
                Decision::Allow
            }
        });
    let mut fake = OPEN.to_vec();
    fake[18] = 1;
    assert!(scene.hub.dispatch(OWNER, &fake).is_err());
    scene.hub.dispatch(PEER, OPEN)?;
    assert!(scene.hub.items.opening.is_empty());
    scene.hub.dispatch(OWNER, OPEN)?;
    let (jobs, mut rx) = mpsc::channel(1);
    let hold = jobs.try_reserve().unwrap();
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    scene.hub.members.get_mut(&OWNER).unwrap().position[2] = 0.0;
    drop(hold);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(rx.is_empty() && scene.hub.items.opening.is_empty());
    scene.hub.members.get_mut(&OWNER).unwrap().position[2] = 1.0;
    scene.hub.dispatch(OWNER, OPEN)?;
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    let Work::Explore(job) = rx.try_recv()? else {
        panic!("missing exploration")
    };
    scene.hub.leave(OWNER);
    job.run(&mut scene.db, &scene.definitions);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(scene.hub.items.stations.is_empty() && scene.hub.items.opening.is_empty());
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.iter()
                .filter(|n| matches!(
                    n,
                    Notice::Cancelled(Event {
                        action: Action::ContainerContents(_),
                        ..
                    })
                ))
                .count(),
            2
        )
    });
    Ok(())
}

/// Every reachable weighted item can be written and reloaded by this server.
///
/// # Errors
///
/// Propagates dictionary and storage codec errors.
///
/// # Panics
///
/// Fails on a missing or misidentified production item.
#[test]
fn stationary_automatic_dictionary() -> anyhow::Result<()> {
    let (names, definitions) = crate::wardrobe::dictionary()?;
    let mut found = HashSet::new();
    for code in 1..=11 {
        let profile = world::loot::Profile::try_from(code).unwrap();
        for seed in 0..1024 {
            for kind in world::loot::roll(seed, [10605, 9964, 1], 1, 0, profile, 32) {
                if found.insert(kind) {
                    let item = Clothing::loot(ItemId(100), kind, &definitions)?;
                    let saved = Clothing::from_record(item.record(), &definitions)?;
                    assert_eq!(item.record(), saved.record());
                }
            }
        }
    }
    assert_eq!(
        names
            .iter()
            .filter(|name| !found.contains(name.as_str()))
            .collect::<Vec<_>>(),
        Vec::<&String>::new()
    );
    Ok(())
}

/// More explored slots than the local registration limit survive startup.
///
/// # Errors
///
/// Propagates initialization, discovery, restart and decoding failures.
///
/// # Panics
///
/// Fails on duplicate identities, eager map loading or a changed saved roll.
#[test]
fn stationary_automatic_scale() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let mut rolled = Vec::new();
    let mut ids = HashSet::new();
    let records = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../world/data/storage.bin"
    ));
    for &[a, b, c, d, z, object, index, _, _] in records.as_chunks::<9>().0.iter().take(1024) {
        let square = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let address = Container::Object {
            square,
            object: object.into(),
            index: index.into(),
        };
        let state = profiles::discover(&mut scene.db, 17, address, &scene.definitions)?;
        let items = state.contents.iter().map(Clothing::id).collect::<Vec<_>>();
        assert!(items.iter().all(|id| ids.insert(*id)));
        rolled.push((address, items));
    }
    assert_eq!(rolled.len(), 1024);
    assert!(rolled.iter().any(|(_, items)| items.is_empty()) && !ids.is_empty());
    profiles::register_station(&scene.db, 17, &["1200", "3400", "0", "2", "0", "8"])?;
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert_eq!(
        profiles::stationary_containers(&scene.db, 17, &scene.definitions)?.len(),
        1
    );
    for (address, items) in rolled {
        let loaded = profiles::discover(&mut scene.db, 17, address, &scene.definitions)?;
        assert!(loaded.contents.iter().map(Clothing::id).eq(items));
    }
    Ok(())
}

#[path = "cartons.rs"]
mod carton_tests;

/// Replays the V946 inventory request before the V948 movement report.
///
/// # Errors
///
/// Propagates fixture, packet, database and delivery errors.
///
/// # Panics
///
/// Fails on remote access, an extra roll, duplicate approval or a lost query.
#[test]
fn yard_interest() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let request = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/station-v946.bin"
    ));
    let key = StationKey {
        square: Square {
            x: 15443,
            y: 2907,
            z: 0,
        },
        object: 1,
        index: 0,
    };
    scene.hub.members.get_mut(&OWNER).unwrap().position = [15444.05, 2905.98, 0.0];
    scene.hub.dispatch(OWNER, request)?;
    scene.hub.dispatch(OWNER, request)?;
    assert!(scene.hub.items.opening.is_empty());
    assert!(scene.hub.items.stations.is_empty());
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    scene.hub.members.get_mut(&OWNER).unwrap().position = [15444.45, 2907.98, 0.0];
    scene
        .hub
        .visible_floor(OWNER, Some([15444.05, 2905.98, 0.0]));
    resolve(&mut scene)?;
    scene.hub.dispatch(OWNER, request)?;
    let replies = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(replies.len(), 1);
    assert!(
        matches!(Packet::decode(&replies[0].1,Source::Server)?,Packet::Add{target:t,..} if t==target(key))
    );
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [Notice::Applied(Event {
                session: OWNER,
                action: Action::ContainerContents(key)
            })]
        )
    });
    Ok(())
}

/// Ensures early interest cannot bypass reach, survive expiry or cross generations.
///
/// # Errors
///
/// Propagates an unexpected admission or valid query failure.
///
/// # Panics
///
/// Fails on authorization without a fresh, nearby and known target.
#[test]
fn approaching_wardrobe_is_not_a_permission() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let hub = &mut scene.hub;
    hub.members.get_mut(&OWNER).unwrap().position[0] += 3.0;
    assert!(hub.dispatch(OWNER, OPEN).is_err());
    hub.members.get_mut(&OWNER).unwrap().position[0] -= 1.0;
    let mut forged = OPEN.to_vec();
    forged[18] = 7;
    assert!(hub.dispatch(OWNER, &forged).is_err());
    hub.dispatch(OWNER, OPEN)?;
    hub.members.get_mut(&OWNER).unwrap().position[0] -= 1.0;
    hub.approach(OWNER, Instant::now() + Duration::from_secs(2));
    assert!(hub.items.approaching.is_empty());
    assert!(hub.items.opening.is_empty());
    hub.members.get_mut(&OWNER).unwrap().position[0] += 1.0;
    hub.dispatch(OWNER, OPEN)?;
    hub.leave(OWNER);
    assert!(hub.items.approaching.is_empty());
    assert!(hub.items.opening.is_empty());
    assert!(hub.dispatch(OWNER, OPEN).is_err());
    Ok(())
}
