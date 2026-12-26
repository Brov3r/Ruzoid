//! A single window injury in the saved player, the private packet and SQLite.

use super::*;
use crate::{accounts::PlayerId, profiles};
use protocol::{
    character::{self, Benefits, Definitions},
    create::CreatePlayer,
    vitals::{Snapshot, State},
};
use rusqlite::{Connection, params};

/// Returns a fully dressed, empty-handed survivor with optional healing `traits`.
///
/// # Errors
///
/// Propagates fixture, definition and character loading failures.
fn healthy(traits: &[&str]) -> anyhow::Result<(Inventory, Definitions)> {
    let (_, mut definitions) = crate::wardrobe::starter()?;
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    for &name in traits {
        request.traits.push(name);
        definitions
            .traits
            .insert(name.to_owned(), Benefits::default());
    }
    let save = character::initial(&request, [12.5, 23.5, 0.0], &definitions)?;
    Ok((Inventory::from_character(&save, &definitions)?, definitions))
}

/// Verifies both branches, all healing speeds and the fixed part boundaries.
///
/// # Errors
///
/// Propagates fixture setup, valid injury and restoration failures.
///
/// # Panics
///
/// Fails on wrong timer units, a changed owner, an altered neighbor or lost damage.
#[test]
fn window_wound_forms() -> anyhow::Result<()> {
    for (traits, scratch, shard) in [
        (&[][..], 16.0, 17.5),
        (&["base:fasthealer"][..], 7.5, 13.0),
        (&["base:slowhealer"][..], 25.0, 26.0),
    ] {
        let (before, definitions) = healthy(traits)?;
        let owner = OnlineId(4);
        let pristine = before.damage_snapshot(owner, 12)?;
        let captured = include_bytes!("../../../../../protocol/tests/fixtures/vitals/167-n33.bin");
        assert_eq!(&pristine[5..9], &captured[5..9]);
        for (index, glass, time) in [(0, false, scratch), (3, true, shard)] {
            let (after, envelope) = strike(&before, owner, index, glass, [0.5; 3])?;
            assert_eq!(envelope.len(), captured.len());
            assert_eq!(&envelope[1594..], &pristine[1594..]);
            let snapshot = Snapshot::decode(&envelope)?;
            assert_eq!(snapshot.player, owner);
            let State::Damage(record) = snapshot.state else {
                panic!()
            };
            assert_eq!(record.max_weight, 12);
            assert_eq!(&record.parts, after.body_parts());
            let part = &record.parts[index];
            assert_eq!(part.health, 90.0);
            assert_eq!(part.injuries, [false, false, !glass]);
            assert_eq!(part.conditions, [true, glass, false, false]);
            assert_eq!(part.stitches, [glass, true, false]);
            assert_eq!(part.symptoms[if glass { 6 } else { 2 }], time);
            let bleed = if glass {
                (time * 0.85 + 7.5) * 0.3
            } else {
                time * 0.45 * 0.2
            };
            assert!((part.symptoms[3] - bleed).abs() < 0.00001);
            let restored = Inventory::from_character(&after.to_character()?, &definitions)?;
            assert_eq!(restored.damage_snapshot(owner, 12)?, envelope);
            assert_eq!(restored.experience()?, before.experience()?);
            assert_eq!(before.health(), [100.0; 17]);
            assert!(strike(&after, owner, index, !glass, [0.5; 3]).is_err());
        }
    }
    Ok(())
}

/// Mixed wounds must leave a previously dressed, variable-width neighbor intact.
///
/// # Errors
///
/// Propagates profile setup, accepted actions or restored body failures.
///
/// # Panics
///
/// Fails if a neighboring dressing changes or an impossible timer is accepted.
#[test]
fn window_wound_record_boundaries() -> anyhow::Result<()> {
    let (inventory, definitions) = healthy(&[])?;
    let mut profile = inventory.to_character()?;
    let healthy_record = inventory.damage_snapshot(OnlineId(0), 12)?;
    let parts_start = profile
        .windows(1581)
        .position(|entry| entry == &healthy_record[13..1594])
        .unwrap();
    let bandaged = include_bytes!("../../../../../protocol/tests/fixtures/vitals/167-n14602.bin");
    let first = 13 + 4 * 93;
    profile.splice(
        parts_start..parts_start + 93,
        bandaged[first..first + 113].iter().copied(),
    );
    let existing = Inventory::from_character(&profile, &definitions)?;
    assert!(existing.body_parts()[0].bandage.is_some());
    let after = existing.with_window_wound(3, true, 19.0, 6.0)?;
    let saved = after.to_character()?;
    assert_eq!(profile.len(), saved.len());
    let restored = Inventory::from_character(&saved, &definitions)?;
    assert_eq!(restored.body_parts()[0], existing.body_parts()[0]);
    assert_eq!(restored.body_parts()[3].symptoms[6], 19.0);
    for (shard, duration, bleed) in [(true, 12.0, 1.0), (false, 11.0, 1.0), (false, 14.0, 7.0)] {
        assert!(
            existing
                .with_window_wound(2, shard, duration, bleed)
                .is_err()
        );
    }
    Ok(())
}

/// Wounds never replace occupied limbs and do not touch the other body parts.
///
/// # Errors
///
/// Propagates setup and valid action failures.
///
/// # Panics
///
/// Fails if a repeat erases a wound or a held object bypasses authorization.
#[test]
fn window_wound_limits() -> anyhow::Result<()> {
    let (mut current, _) = healthy(&[])?;
    let owner = OnlineId(0);
    let mut held = current.clone();
    let belt = held.ids().next().unwrap();
    held.set_worn(belt, false)?;
    held.equip(belt, protocol::equipment::Hand::Both)?;
    assert!(window(&held, owner).is_err());
    assert!(window(&current, OnlineId(-1)).is_err());
    for (index, glass, time, bleed) in [
        (4, false, 14.0, 1.0),
        (1, true, 1.0, 2.0),
        (0, false, 12.0, 0.0),
        (2, false, f32::NAN, 1.5),
    ] {
        assert!(
            current
                .with_window_wound(index, glass, time, bleed)
                .is_err()
        );
    }
    for previous in 0..4 {
        let (next, bytes) = window(&current, owner)?;
        let State::Damage(record) = Snapshot::decode(&bytes)?.state else {
            panic!()
        };
        assert_eq!(record.max_weight, if previous >= 2 { 11 } else { 12 });
        assert_eq!(
            next.health().iter().filter(|h| **h == 90.0).count(),
            previous + 1
        );
        for (old, new) in current.body_parts().iter().zip(next.body_parts()) {
            if !old.unwounded() {
                assert_eq!(old, new);
            }
        }
        current = next;
    }
    assert!(window(&current, owner).is_err());
    Ok(())
}

/// The enclosing transaction controls durability and preserves newer coordinates.
///
/// # Errors
///
/// Propagates fixture setup, SQL failures and invalid saved records.
///
/// # Panics
///
/// Fails on an accepted stale owner, partial rollback or overwritten inventory.
#[test]
fn window_wound_storage() -> anyhow::Result<()> {
    let (before, definitions) = healthy(&[])?;
    let (next, owner) = window(&before, OnlineId(4))?;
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
    let position = [29.5, 38.5, 1.0];
    profiles::save_position(&db, player, 17, position)?;
    let tx = db.transaction()?;
    save(&tx, player, 17, &before, &next)?;
    tx.rollback()?;
    let mut mixed = next.clone();
    let belt = mixed.ids().next().unwrap();
    mixed.set_worn(belt, false)?;
    let tx = db.transaction()?;
    assert!(save(&tx, player, 17, &before, &mixed).is_err());
    assert!(save(&tx, player, 18, &before, &next).is_err());
    assert!(save(&tx, PlayerId(2), 17, &before, &next).is_err());
    save(&tx, player, 17, &before, &next)?;
    assert!(save(&tx, player, 17, &before, &next).is_err());
    tx.commit()?;
    let stored: Vec<u8> = db.query_row("SELECT character FROM characters", [], |row| row.get(0))?;
    assert_eq!(
        &stored[10..22],
        position.map(f32::to_be_bytes).as_flattened()
    );
    let restored = Inventory::from_character(&stored, &definitions)?;
    assert_eq!(restored.damage_snapshot(OnlineId(4), 12)?, owner);
    Ok(())
}
