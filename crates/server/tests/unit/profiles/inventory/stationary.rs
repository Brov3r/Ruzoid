//! Storage tests for operator-defined stationary targets and one-time loot.

use super::*;
use protocol::equipment::Container;

/// Returns a placement of `item` on a neighboring tile with no map registration.
///
/// # Errors
///
/// Propagates invalid placement or item encoding errors.
fn adjacent(item: &Clothing) -> anyhow::Result<FloorDrop> {
    let mut drop = placement(item)?;
    drop.square.x += 1;
    drop.body = floor_item(item.item(), drop.square, 0, [0.5, 0.5, 0.0], 1.0)?;
    Ok(drop)
}

/// Registers one empty slot at `index` on a test map object in `db`.
///
/// The slot accepts `capacity` instances. The `seed` flag explicitly selects
/// the supported schoolbag for initial generation.
///
/// # Errors
///
/// Propagates rejected operator configuration or SQLite failures.
fn register(db: &Connection, index: i16, capacity: u8, seed: bool) -> anyhow::Result<()> {
    db.execute(
        "INSERT INTO stationary_containers
           (reset_id,x,y,z,object_index,container_index,capacity,initial_item)
         VALUES(17,100,200,1,7,?1,?2,?3)",
        params![index, capacity, seed.then_some("Base.Bag_Schoolbag")],
    )?;
    Ok(())
}

/// Stores a server-generated `item` under `index` in `db` before startup.
///
/// # Errors
///
/// Propagates failures to insert the supplied root.
fn populate_slot(db: &Connection, index: i16, item: &Clothing) -> anyhow::Result<()> {
    db.execute(
        "INSERT INTO stationary_items
           (reset_id,x,y,z,object_index,container_index,item_id,record)
         VALUES(17,100,200,1,7,?1,?2,?3)",
        params![index, item.id().0, item.record()],
    )?;
    Ok(())
}

/// Skips all reserved IDs and keeps a claimed loot slot empty after restart.
///
/// # Errors
///
/// Propagates setup, successful transfers and restoration failures.
///
/// # Panics
///
/// Fails if a bag appears without a request, collides, respawns or overwrites loot.
#[test]
fn stationary_loot_is_opt_in_and_once_per_reset() -> anyhow::Result<()> {
    let (mut db, definitions, mut inventory) = packed_inventory()?;
    let owner = PlayerId(1);
    creation(owner, &inventory)?.execute(&db)?;
    adjacent(&Clothing::schoolbag(ItemId(4), &definitions)?)?.insert(&db, 17)?;
    assert!(stationary_containers(&db, 17, &definitions)?.is_empty());
    register(&db, 0, 1, true)?;
    register(&db, 1, 2, true)?;
    register(&db, 2, 1, false)?;
    populate_slot(&db, 1, &Clothing::schoolbag(ItemId(5), &definitions)?)?;
    restore_inventory(&db, 17, &definitions)?;
    let slots = stationary_containers(&db, 17, &definitions)?;
    assert_eq!(slots.len(), 3);
    let source = &slots[0];
    assert_eq!(
        source.target,
        Container::Object {
            square: [100, 200, 1],
            object: 7,
            index: 0
        }
    );
    assert_eq!(source.contents.len(), 1);
    let loot = &source.contents[0];
    assert_eq!(loot.id(), ItemId(6));
    assert!(loot.is_bag());
    assert_eq!(slots[1].contents.len(), 1);
    assert_eq!(slots[1].contents[0].id(), ItemId(5));
    assert!(slots[2].contents.is_empty());
    for id in 1..=6 {
        assert!(reserve(&db, 17, ItemId(id)).is_err());
    }

    let before = inventory.to_character()?;
    inventory.insert(loot.clone())?;
    let after = inventory.to_character()?;
    replace_stationary(&mut db, owner, 17, &before, &after, source, loot)?;
    initialize(&db)?;
    restore_inventory(&db, 17, &definitions)?;
    assert!(
        stationary_containers(&db, 17, &definitions)?[0]
            .contents
            .is_empty()
    );
    assert!(stationary_containers(&db, 18, &definitions)?.is_empty());
    assert_eq!(load_character(&db, owner, 17)?.unwrap().bytes, after);
    let marked: i32 = db.query_row(
        "SELECT count(*) FROM stationary_containers WHERE initialized=1",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(marked, 3);
    Ok(())
}

/// Transfers a worn tree, rejects stale metadata and allows exactly one withdrawal.
///
/// # Errors
///
/// Propagates failures outside deliberate capacity, stale and rollback cases.
///
/// # Panics
///
/// Fails on missing descendants, a lost checkpoint or a partial or duplicate move.
#[test]
fn stationary_tree_transfer_compares_both_owners() -> anyhow::Result<()> {
    let (mut db, definitions, mut inventory) = packed_inventory()?;
    let first = PlayerId(1);
    let second = PlayerId(2);
    inventory.set_worn(ItemId(1), true)?;
    creation(first, &inventory)?.execute(&db)?;
    let before = inventory.to_character()?;
    let tree = inventory.take(ItemId(1))?;
    let empty = inventory.to_character()?;
    creation(second, &inventory)?.execute(&db)?;
    register(&db, 0, 2, false)?;
    register(&db, 1, 3, false)?;
    restore_inventory(&db, 17, &definitions)?;
    let targets = stationary_containers(&db, 17, &definitions)?;
    let put = |db: &mut Connection, target| {
        replace_stationary(db, first, 17, &before, &empty, target, &tree)
    };
    assert!(put(&mut db, &targets[0]).is_err());
    assert_eq!(load_character(&db, first, 17)?.unwrap().bytes, before);
    let position = [100.25, 200.5, 1.0];
    save_position(&db, first, 17, position)?;
    put(&mut db, &targets[1])?;
    assert!(put(&mut db, &targets[1]).is_err());
    restore_inventory(&db, 17, &definitions)?;
    let slots = stationary_containers(&db, 17, &definitions)?;
    assert!(slots[0].contents.is_empty());
    let full = &slots[1];
    assert_eq!(full.contents.len(), 1);
    assert_eq!(full.contents[0].record(), tree.record());
    inventory.insert(tree.clone())?;
    let received = inventory.to_character()?;
    let take = |db: &mut Connection, player| {
        replace_stationary(db, player, 17, &empty, &received, full, &tree)
    };
    db.execute(
        "UPDATE stationary_containers SET capacity=4 WHERE container_index=1",
        [],
    )?;
    assert!(take(&mut db, second).is_err());
    db.execute_batch(
        "UPDATE stationary_containers SET capacity=3 WHERE container_index=1;
         CREATE TRIGGER reject_claim BEFORE DELETE ON stationary_items
         BEGIN SELECT RAISE(ABORT,'blocked claim'); END;",
    )?;
    assert!(
        take(&mut db, second)
            .unwrap_err()
            .to_string()
            .contains("blocked claim")
    );
    assert_eq!(load_character(&db, second, 17)?.unwrap().bytes, empty);
    db.execute_batch("DROP TRIGGER reject_claim")?;
    take(&mut db, second)?;
    assert!(take(&mut db, first).is_err());
    restore_inventory(&db, 17, &definitions)?;
    let stored = load_character(&db, first, 17)?.unwrap();
    assert_eq!(stored.position, position);
    assert!(
        Inventory::from_character(&stored.bytes, &definitions)?
            .items()
            .is_empty()
    );
    assert_eq!(load_character(&db, second, 17)?.unwrap().bytes, received);
    assert!(
        stationary_containers(&db, 17, &definitions)?[1]
            .contents
            .is_empty()
    );
    Ok(())
}

/// A duplicate below a stationary root aborts startup before authorized seeding.
///
/// # Errors
///
/// Propagates setup or inspection failures.
///
/// # Panics
///
/// Fails if a descendant collides with floor ownership or a failed scan seeds loot.
#[test]
fn stationary_duplicates_include_nested_children() -> anyhow::Result<()> {
    let (db, definitions, inventory) = packed_inventory()?;
    register(&db, 0, 1, true)?;
    register(&db, 1, 3, false)?;
    populate_slot(&db, 1, &inventory.items()[0])?;
    let duplicate = Clothing::schoolbag(ItemId(3), &definitions)?;
    assert!(placement(&duplicate)?.insert(&db, 17).is_err());
    adjacent(&duplicate)?.insert(&db, 17)?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    assert!(
        stationary_containers(&db, 17, &definitions)?[0]
            .contents
            .is_empty()
    );
    reserve(&db, 17, ItemId(1))?;
    Ok(())
}

/// Local registration neither replaces existing slots nor aliases a floor index.
///
/// # Errors
///
/// Propagates setup, registration, snapshot or restoration failures.
///
/// # Panics
///
/// Fails if a bad command modifies the world or permits another loot issue.
#[test]
fn stationary_registration_guards() -> anyhow::Result<()> {
    let (db, definitions, _) = packed_inventory()?;
    placement(&Clothing::schoolbag(ItemId(4), &definitions)?)?.insert(&db, 17)?;
    for fields in [
        &["100", "200", "1", "0", "0", "5"][..],
        &["101", "200", "1", "0", "-1", "5"],
        &["101", "200", "1", "0", "0", "33"],
        &["101", "200", "1", "0", "0", "2", "Other"],
        &["101", "200", "1", "0"],
    ] {
        assert!(register_station(&db, 17, fields).is_err());
    }
    let fields = ["101", "200", "1", "0", "0", "2"];
    register_station(&db, 17, &fields)?;
    assert!(register_station(&db, 17, &fields).is_err());
    assert!(
        adjacent(&Clothing::schoolbag(ItemId(5), &definitions)?)?
            .insert(&db, 17)
            .is_err()
    );
    restore_inventory(&db, 17, &definitions)?;
    let contents = stationary_containers(&db, 17, &definitions)?;
    assert_eq!(contents.len(), 1);
    assert!(contents[0].contents.is_empty());
    Ok(())
}

/// Failed generation rolls back previously inserted loot and all reservation flags.
///
/// # Errors
///
/// Propagates setup, inspection and legitimate startup failures.
///
/// # Panics
///
/// Fails on partial seeding, reused identities or an unbounded registration count.
#[test]
fn stationary_startup_is_bounded_and_atomic() -> anyhow::Result<()> {
    let (db, definitions, _) = packed_inventory()?;
    register(&db, 0, 1, true)?;
    register(&db, 1, 1, true)?;
    db.execute_batch(
        "CREATE TRIGGER reject_loot BEFORE INSERT ON stationary_items
         WHEN NEW.container_index=1 BEGIN SELECT RAISE(ABORT,'blocked loot'); END;",
    )?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    for table in ["stationary_items", "temp.inventory_ids"] {
        let total: i32 =
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?;
        assert_eq!(total, 0);
    }
    db.execute_batch("DROP TRIGGER reject_loot")?;
    restore_inventory(&db, 17, &definitions)?;
    let slots = stationary_containers(&db, 17, &definitions)?;
    assert_ne!(slots[0].contents[0].id(), slots[1].contents[0].id());
    for index in 2..256 {
        register(&db, index, 1, false)?;
    }
    assert_eq!(stationary_containers(&db, 17, &definitions)?.len(), 256);
    register(&db, 256, 1, false)?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    Ok(())
}
