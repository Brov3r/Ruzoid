//! Inventory compare-and-swap, rollback and bounded world reload.
use super::*;
use crate::profiles::{initialize, save_position};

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
