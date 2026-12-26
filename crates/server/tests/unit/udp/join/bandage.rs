//! Dressing effects, practice eligibility, item ownership and atomic reload.

#[path = "bandage/removal.rs"]
mod removal;

use super::*;
use crate::{accounts::PlayerId, profiles};
use protocol::{
    character::{self, Benefits, Clothing, Definitions},
    create::CreatePlayer,
    equipment::{Hand, ItemId, Source},
};
use rusqlite::{Connection, params};

/// Creates the recorded injury and two clean rags for `traits` and `level`.
///
/// Returns the owner, trusted definitions and stock request.
///
/// # Errors
///
/// Propagates creation, item authorization and fixture decoding errors.
fn injured(traits: &[&str], level: i32) -> anyhow::Result<(Inventory, Definitions, ApplyBandage)> {
    let (_, mut definitions) = crate::wardrobe::starter()?;
    definitions.register_plain("RippedSheets", 3771, 100)?;
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    if level > 0 {
        definitions.professions.insert(
            request.profession.to_owned(),
            Benefits {
                boosts: vec![("Doctor".to_owned(), level)],
                ..Benefits::default()
            },
        );
    }
    for &name in traits {
        request.traits.push(name);
        definitions
            .traits
            .insert(name.to_owned(), Benefits::default());
    }
    let bytes = character::initial(&request, [12.5, 23.5, 0.0], &definitions)?;
    let mut survivor =
        Inventory::from_character(&bytes, &definitions)?.with_window_wound(3, false, 16.0, 2.0)?;
    let apply = ApplyBandage::decode(
        include_bytes!("../../../../../protocol/tests/fixtures/equipment/apply-bandage.bin"),
        OnlineId(0),
    )?;
    for id in [apply.item, ItemId(2332)] {
        survivor.insert(Clothing::loot(id, "RippedSheets", &definitions)?)?;
    }
    Ok((survivor, definitions, apply))
}

/// The script sends bit eight for both dressing branches and panic in the full stats.
///
/// # Errors
///
/// Propagates fixture setup, valid treatment and snapshot decoder failures.
///
/// # Panics
///
/// Fails on an extra delta, invalid mask, wrong stat, truncated or oversized payload.
#[test]
fn treatment_stat_delta() -> anyhow::Result<()> {
    let owner = OnlineId(0);
    for (traits, expected) in [(&[][..], false), (&["base:hemophobic"][..], true)] {
        let (initial, defs, request) = injured(traits, 0)?;
        let covered = prepare(&initial, owner, request)?;
        let rag = Clothing::loot(ItemId(777), "RippedSheets", &defs)?;
        let exposed = remove(&covered.after, owner, request.part, rag)?;
        for (treatment, panic) in [(&covered, 50.0), (&exposed, 100.0)] {
            assert_eq!(treatment.delta.is_some(), expected);
            let Some(delta) = &treatment.delta else {
                continue;
            };
            assert_eq!(
                delta.as_slice(),
                [0x86, 0, 27, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0]
            );
            assert_eq!(
                Snapshot::decode(delta)?.state,
                State::StatsDelta {
                    mask: 0x100,
                    values: vec![treatment.after.saved_stats()?[8]],
                }
            );
            let (12, full) = treatment.messages.last().unwrap() else {
                panic!()
            };
            let State::Stats { stats, .. } = Snapshot::decode(full)?.state else {
                panic!()
            };
            assert_eq!(stats[13], panic);
            assert!(Snapshot::decode(&delta[..12]).is_err());
            let mut long = delta.clone();
            long.push(0);
            assert!(Snapshot::decode(&long).is_err());
        }
    }
    Ok(())
}

/// Checks live-request authority, one-time eligibility and all owner projections.
///
/// # Errors
///
/// Propagates valid treatment, snapshot and recovery failures.
///
/// # Panics
///
/// Fails on replay, wrong timer units, a missing rag or restored injury drift.
#[test]
fn dressing_authority() -> anyhow::Result<()> {
    let (before, defs, request) = injured(&[], 0)?;
    let owner = OnlineId(0);
    for bad in [
        ApplyBandage { part: 2, ..request },
        ApplyBandage {
            item: ItemId(44),
            ..request
        },
        ApplyBandage {
            item: before.ids().next().unwrap(),
            ..request
        },
    ] {
        assert!(prepare(&before, owner, bad).is_err());
    }
    let mut held = before.clone();
    held.equip(request.item, Hand::Primary)?;
    assert!(prepare(&held, owner, request).is_err());
    for life in [0.0, 2.49, 3.0, f32::NAN] {
        assert!(before.with_rag(request, life).is_err());
    }
    let treatment = prepare(&before, owner, request)?;
    let after = treatment.after;
    assert_eq!(treatment.duration, Duration::from_millis(2400));
    assert!(before.get(request.item).is_some());
    assert!(after.get(request.item).is_none());
    assert!(after.get(ItemId(2332)).is_some());
    assert!(
        prepare(
            &after,
            owner,
            ApplyBandage {
                item: ItemId(2332),
                ..request
            }
        )
        .is_err()
    );
    let [(1, removal), (10, damage), (11, progress)] = treatment.messages.as_slice() else {
        panic!()
    };
    let Packet::Remove { target, item } = Packet::decode(removal, Source::Server)? else {
        panic!()
    };
    assert_eq!(target, Container::Inventory(Actor::Online(owner)));
    assert_eq!(item, request.item);
    let State::Damage(record) = Snapshot::decode(damage)?.state else {
        panic!()
    };
    assert_eq!(&record.parts, after.body_parts());
    let part = &record.parts[3];
    assert_eq!(part.injuries, [false; 3]);
    assert_eq!(part.conditions, [false; 4]);
    assert_eq!(part.stitches, [false; 3]);
    assert_eq!(part.health, 90.0);
    assert_eq!(part.symptoms, before.body_parts()[3].symptoms);
    let band = part.bandage.as_ref().unwrap();
    assert_eq!(band.kind, "Base.RippedSheets");
    assert!((2.5..3.0).contains(&band.life));
    assert_eq!(damage.len(), 2353 + 21);
    let State::Xp(xp) = Snapshot::decode(progress)?.state else {
        panic!()
    };
    assert_eq!(xp.experience.last(), Some(&("Doctor".to_owned(), 1.25)));
    assert_eq!(xp.levels, before.experience()?.levels);
    let mut save = after.to_character()?;
    let loaded = Inventory::from_character(&save, &defs)?;
    assert_eq!(loaded.experience()?, xp);
    assert_eq!(loaded.body_parts(), after.body_parts());
    let doctor = save
        .windows(8)
        .position(|entry| entry == b"\x00\x06Doctor")
        .unwrap()
        + 8;
    save[doctor..doctor + 4].copy_from_slice(&1000.0f32.to_be_bytes());
    assert!(Inventory::from_character(&save, &defs).is_err());
    Ok(())
}

/// A shard remains in the wound when covering it and after removing the dressing.
///
/// # Errors
///
/// Propagates verified injury, dressing and owner message encoding failures.
///
/// # Panics
///
/// Fails if the mask loses either timer, writes a scratch or reopens bandage XP.
#[test]
fn dressing_limb_shard() -> anyhow::Result<()> {
    let (before, defs, request) = injured(&["base:hemophobic"], 0)?;
    let wounded = before.with_window_wound(1, true, 19.0, 4.0)?;
    let request = ApplyBandage { part: 1, ..request };
    let after = wounded.with_rag(request, 2.75)?;
    let rag = Clothing::loot(ItemId(7254), "RippedSheets", &defs)?;
    let exposed = after.without_rag(1, rag)?;
    for (inventory, flag) in [(&after, 0), (&exposed, 1)] {
        let body = inventory.sync_dressing(OnlineId(0), 1)?;
        assert_eq!(body[5], 1);
        assert_eq!(body[16], flag);
        assert_eq!(body[18], flag);
        assert_eq!(&body[29..33], &4.0_f32.to_be_bytes());
        assert_eq!(&body[33..37], &19.0_f32.to_be_bytes());
        assert_eq!(&body[body.len() - 6..], &[0; 6]);
    }
    Ok(())
}

/// Medical training and learner traits scale only authorized experience.
///
/// # Errors
///
/// Propagates setup and survivor reload failures.
///
/// # Panics
///
/// Fails if a dressing grants a level, loses glass or exceeds the panic cap.
#[test]
fn dressing_traits_and_shards() -> anyhow::Result<()> {
    for (level, learner, gain) in [
        (1, "base:fastlearner", 6.5),
        (2, "base:slowlearner", 4.655),
        (6, "base:fastlearner", 10.79),
    ] {
        let (before, defs, request) = injured(&[learner, "base:hemophobic"], level)?;
        let initial = before.experience()?.experience.last().unwrap().1;
        let first = prepare(&before, OnlineId(0), request)?;
        assert_eq!(
            first.duration,
            Duration::from_millis(u64::try_from(120 - level * 4)? * 20)
        );
        let new = first.after.experience()?.experience.last().unwrap().1;
        assert!((new - initial - gain).abs() < 0.001);
        let second_wound = first.after.with_window_wound(1, true, 19.0, 4.0)?;
        let second = prepare(
            &second_wound,
            OnlineId(0),
            ApplyBandage {
                item: ItemId(2332),
                part: 1,
                ..request
            },
        )?;
        for (treatment, panic) in [(first, 50.0), (second, 100.0)] {
            let (12, stats) = treatment.messages.last().unwrap() else {
                panic!()
            };
            let State::Stats {
                stats, nutrition, ..
            } = Snapshot::decode(stats)?.state
            else {
                panic!()
            };
            assert_eq!(stats[13], panic);
            assert_eq!(nutrition, [800.0, 0.0, 0.0, 0.0, 80.0]);
            let restored = Inventory::from_character(&treatment.after.to_character()?, &defs)?;
            assert_eq!(restored.experience()?, treatment.after.experience()?);
            assert_eq!(restored.experience()?.levels, before.experience()?.levels);
            if panic == 100.0 {
                assert!(restored.body_parts()[1].stitches[0]);
                assert_eq!(restored.body_parts()[1].symptoms[6], 19.0);
            }
        }
    }
    Ok(())
}

/// Four first aid awards preserve their independent timers and match the stock increment.
///
/// # Errors
///
/// Propagates authorized dressing, wound, fixture and reload errors.
///
/// # Panics
///
/// Fails on an extra award, timer loss, early level or truncated private snapshot.
#[test]
fn dressing_four_limbs() -> anyhow::Result<()> {
    let State::Xp(stock) = Snapshot::decode(include_bytes!(
        "../../../../../protocol/tests/fixtures/vitals/172-n14606.bin"
    ))?
    .state
    else {
        panic!()
    };
    let observed = stock
        .experience
        .iter()
        .find(|(name, _)| name == "Doctor")
        .unwrap()
        .1;
    assert_eq!(observed, 1.25);
    let (mut current, defs, request) = injured(&[], 0)?;
    for (count, (part, item)) in [
        (3u8, request.item),
        (1, ItemId(2332)),
        (2, ItemId(99)),
        (0, ItemId(98)),
    ]
    .into_iter()
    .enumerate()
    {
        if part != 3 {
            let bleeding = if part < 2 { 1.6 } else { 2.4 };
            current = current.with_window_wound(usize::from(part), false, 16.0, bleeding)?;
        }
        if count >= 2 {
            current.insert(Clothing::loot(item, "RippedSheets", &defs)?)?;
        }
        let treatment = prepare(
            &current,
            OnlineId(0),
            ApplyBandage {
                part,
                item,
                ..request
            },
        )?;
        let encoded = treatment.after.to_character()?;
        let restored = Inventory::from_character(&encoded, &defs)?;
        let State::Damage(record) = Snapshot::decode(&treatment.messages[1].1)?.state else {
            panic!()
        };
        assert_eq!(&record.parts, restored.body_parts());
        assert_eq!(treatment.messages[1].1.len(), 2353 + (count + 1) * 21);
        let xp = restored.experience()?;
        assert_eq!(
            xp.experience.last().unwrap().1,
            f32::from(u8::try_from(count + 1)?) * observed
        );
        assert!(xp.levels.iter().all(|(name, _)| name != "Doctor"));
        current = restored;
    }
    assert!(super::super::wound::window(&current, OnlineId(0)).is_err());
    Ok(())
}

/// Tests stale saves, input reservations, unrelated losses and checkpoint merges.
///
/// # Errors
///
/// Propagates unexpected database and profile failures.
///
/// # Panics
///
/// Fails on lost movement, leaked consumption after rollback or repeated XP.
#[test]
fn dressing_atomicity() -> anyhow::Result<()> {
    let (before, defs, request) = injured(&[], 0)?;
    let after = prepare(&before, OnlineId(0), request)?.after;
    let mut db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
        INSERT INTO players VALUES(1,'Survivor');",
    )?;
    profiles::initialize(&db)?;
    db.execute(
        "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
        VALUES(1,17,0,253,12.5,23.5,0,?1)",
        params![before.to_character()?],
    )?;
    let player = PlayerId(1);
    let position = [111.5, 29.5, 0.0];
    profiles::save_position(&db, player, 17, position)?;
    let tx = db.transaction()?;
    assert!(save(&tx, player, 17, &before, &after, request).is_err());
    tx.rollback()?;
    profiles::restore_inventory(&db, 17, &defs)?;
    let mut tampered = after.clone();
    tampered.take(ItemId(2332))?;
    let tx = db.transaction()?;
    assert!(save(&tx, player, 17, &before, &tampered, request).is_err());
    save(&tx, player, 17, &before, &after, request)?;
    tx.rollback()?;
    let tx = db.transaction()?;
    save(&tx, player, 17, &before, &after, request)?;
    assert!(save(&tx, player, 17, &before, &after, request).is_err());
    tx.commit()?;
    let saved: Vec<u8> = db.query_row("SELECT character FROM characters", [], |row| row.get(0))?;
    assert_eq!(
        &saved[10..22],
        position.map(f32::to_be_bytes).as_flattened()
    );
    let restored = Inventory::from_character(&saved, &defs)?;
    assert_eq!(restored.experience()?, after.experience()?);
    assert!(restored.get(request.item).is_none());
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM temp.inventory_ids WHERE item_id=?1",
            params![request.item.0],
            |row| row.get::<_, i64>(0)
        )?,
        0
    );
    Ok(())
}
