//! Positive-life rag return, repeated applications and durable experience gates.

use super::*;
use crate::udp::join::vitals::Status;

/// Checks a complete removal and reapplication on the captured scratch.
///
/// # Errors
///
/// Propagates valid dressing, reload and owner response failures.
///
/// # Panics
///
/// Fails on duplicate items, repeated XP, wrong duration or altered wound timers.
#[test]
fn rag_return_cycles() -> anyhow::Result<()> {
    let owner = OnlineId(0);
    let (fresh, defs, request) = injured(&["base:fastlearner"], 2)?;
    let first = prepare(&fresh, owner, request)?;
    let xp = first.after.experience()?;
    let mut covered = first.after;
    for id in [ItemId(19), ItemId(20), ItemId(21)] {
        let rag = Clothing::loot(id, "RippedSheets", &defs)?;
        let removed = remove(&covered, owner, request.part, rag.clone())?;
        assert_eq!(removed.duration, Duration::from_millis(2240));
        let [(1, add), (10, body)] = removed.messages.as_slice() else {
            panic!()
        };
        let Packet::Add { target, groups } = Packet::decode(add, Source::Server)? else {
            panic!()
        };
        assert_eq!(target, Container::Inventory(Actor::Online(owner)));
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].item.id, id);
        assert_eq!(groups[0].item.registry, 3771);
        assert!(groups[0].second.is_none());
        let exposed = Inventory::from_character(&removed.after.to_character()?, &defs)?;
        assert_eq!(exposed.experience()?, xp);
        let mut original = fresh.body_parts()[3].clone();
        original.stitches[1] = false;
        assert_eq!(exposed.body_parts()[3], original);
        let State::Damage(record) = Snapshot::decode(body)?.state else {
            panic!()
        };
        assert_eq!(record.parts[3], original);
        assert_eq!(record.max_weight, 12);
        assert!(
            remove(
                &exposed,
                owner,
                request.part,
                Clothing::loot(ItemId(82), "RippedSheets", &defs)?
            )
            .is_err()
        );
        assert_eq!(exposed.get(id).unwrap().record(), rag.record());
        let reapplied = prepare(
            &exposed,
            owner,
            ApplyBandage {
                item: id,
                ..request
            },
        )?;
        covered = Inventory::from_character(&reapplied.after.to_character()?, &defs)?;
        assert_eq!(covered.experience()?, xp);
        assert!(covered.get(id).is_none());
        assert!(covered.body_parts()[3].bandage.is_some());
        assert_eq!(covered.items().len() + 1, fresh.items().len());
    }
    Ok(())
}

/// A reopened shard retains glass, raises panic and changes carry weight on admission.
///
/// # Errors
///
/// Propagates snapshot, saved state and dressing failures.
///
/// # Panics
///
/// Fails on erased glass, further practice, unexpected medication or inconsistent carry limits.
#[test]
fn rag_return_shard_and_entry() -> anyhow::Result<()> {
    let owner = OnlineId(4);
    let (initial, defs, mut request) = injured(&["base:hemophobic", "base:slowlearner"], 1)?;
    let wounded = initial.with_window_wound(1, true, 19.0, 4.0)?;
    request.part = 1;
    let covered = prepare(&wounded, owner, request)?;
    let removed = remove(
        &covered.after,
        owner,
        1,
        Clothing::loot(ItemId(43), "RippedSheets", &defs)?,
    )?;
    let [(1, _), (10, body), (12, panic)] = removed.messages.as_slice() else {
        panic!()
    };
    let State::Stats { stats, .. } = Snapshot::decode(panic)?.state else {
        panic!()
    };
    assert_eq!(stats[13], 100.0);
    let exposed = Inventory::from_character(&removed.after.to_character()?, &defs)?;
    let arm = &exposed.body_parts()[1];
    assert_eq!(arm.conditions, [true, true, false, false]);
    assert_eq!(arm.stitches, [true, false, false]);
    assert_eq!(arm.symptoms, wounded.body_parts()[1].symptoms);
    let reopened = prepare(
        &exposed,
        owner,
        ApplyBandage {
            item: ItemId(43),
            ..request
        },
    )?;
    let again = Inventory::from_character(&reopened.after.to_character()?, &defs)?;
    assert_eq!(again.treatment_stats(owner)?, *panic);
    for (profile, limit) in [(&covered.after, 12), (&exposed, 11), (&again, 12)] {
        assert_eq!(profile.experience()?, covered.after.experience()?);
        let [(channel, damage), _, _, (effects_channel, effects)] =
            Status::read(profile)?.messages(owner)?;
        assert_eq!(effects_channel, protocol::raknet::Channel(13));
        assert_eq!(
            effects,
            include_bytes!("../../../../../../protocol/tests/fixtures/vitals/171-n33.bin")
        );
        assert_eq!(channel, protocol::raknet::Channel(10));
        if limit == 11 {
            assert_eq!(damage, *body);
        }
        let State::Damage(snapshot) = Snapshot::decode(&damage)?.state else {
            panic!()
        };
        assert_eq!(snapshot.max_weight, limit);
    }
    Ok(())
}

/// Wrong items and exhausted capacity cannot undo a dressing.
///
/// # Errors
///
/// Propagates setup or valid root item allocation failures.
///
/// # Panics
///
/// Fails if a foreign part, identity collision, substitute or overflow creates an item.
#[test]
fn rag_return_constraints() -> anyhow::Result<()> {
    let (initial, defs, request) = injured(&[], 0)?;
    let owner = OnlineId(0);
    let mut covered = prepare(&initial, owner, request)?.after;
    let rag = Clothing::loot(ItemId(33), "RippedSheets", &defs)?;
    for part in [0, 1, 2, 4, 17, 255] {
        assert!(remove(&covered, owner, part, rag.clone()).is_err());
    }
    assert!(
        remove(
            &covered,
            owner,
            3,
            Clothing::loot(ItemId(2332), "RippedSheets", &defs)?
        )
        .is_err()
    );
    assert!(
        remove(
            &covered,
            owner,
            3,
            Clothing::loot(ItemId(77), "Belt2", &defs)?
        )
        .is_err()
    );
    while covered.items().len() < 32 {
        let id = ItemId(22000 + i32::try_from(covered.items().len())?);
        covered.insert(Clothing::loot(id, "RippedSheets", &defs)?)?;
    }
    assert!(remove(&covered, owner, 3, rag).is_err());
    assert!(covered.body_parts()[3].bandage.is_some());
    Ok(())
}

/// Checks rollback, conflicts across world instances, and the saved replacement rag.
///
/// # Errors
///
/// Propagates unexpected database errors and rejected valid transitions.
///
/// # Panics
///
/// Fails on duplicate issuance, reopening without commit or XP drift.
#[test]
fn rag_return_atomicity() -> anyhow::Result<()> {
    let (initial, defs, request) = injured(&[], 0)?;
    let covered = prepare(&initial, OnlineId(0), request)?.after;
    let id = ItemId(19);
    let next = remove(
        &covered,
        OnlineId(0),
        3,
        Clothing::loot(id, "RippedSheets", &defs)?,
    )?
    .after;
    let mut db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
        INSERT INTO players VALUES(1,'Survivor');",
    )?;
    profiles::initialize(&db)?;
    db.execute(
        "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
        VALUES(1,17,0,253,12.5,23.5,0,?1)",
        params![covered.to_character()?],
    )?;
    profiles::restore_inventory(&db, 17, &defs)?;
    let player = PlayerId(1);
    let position = [111.5, 29.5, 0.0];
    profiles::save_position(&db, player, 17, position)?;
    let tx = db.transaction()?;
    tx.execute("INSERT INTO temp.inventory_ids VALUES (17,?1)", [id.0])?;
    assert!(save_removal(&tx, player, 17, &covered, &next, 3, id).is_err());
    tx.rollback()?;
    let tx = db.transaction()?;
    assert!(save_removal(&tx, player, 17, &covered, &next, 2, id).is_err());
    assert!(save_removal(&tx, player, 17, &covered, &next, 3, ItemId(2332)).is_err());
    let mut extra = next.clone();
    extra.take(ItemId(2332))?;
    assert!(save_removal(&tx, player, 17, &covered, &extra, 3, id).is_err());
    save_removal(&tx, player, 17, &covered, &next, 3, id)?;
    tx.rollback()?;
    let tx = db.transaction()?;
    save_removal(&tx, player, 17, &covered, &next, 3, id)?;
    assert!(save_removal(&tx, player, 17, &covered, &next, 3, id).is_err());
    tx.commit()?;
    let saved: Vec<u8> = db.query_row("SELECT character FROM characters", [], |row| row.get(0))?;
    assert_eq!(
        &saved[10..22],
        position.map(f32::to_be_bytes).as_flattened()
    );
    let restored = Inventory::from_character(&saved, &defs)?;
    assert_eq!(restored.experience()?, covered.experience()?);
    assert_eq!(
        restored.get(id).unwrap().garment().kind,
        "Base.RippedSheets"
    );
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM temp.inventory_ids WHERE reset_id=17 AND item_id=?1",
            [id.0],
            |row| row.get::<_, i64>(0)
        )?,
        1
    );
    Ok(())
}
