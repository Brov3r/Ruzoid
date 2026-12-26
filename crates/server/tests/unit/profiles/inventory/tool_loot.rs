//! First access, identity custody and restart of generated construction tools.

use super::*;
use crate::profiles::{self, Job, NewPlayer, load_character};
use world::loot::{Profile, construction};

/// One verified thirty-unit general storage slot, used solely as a test fixture.
const SQUARE: [i32; 3] = [10602, 9613, 0];

/// Opens a fresh test world with the desired construction bundle starting in `key`.
///
/// # Errors
///
/// Propagates schema, registry, seed and reservation errors.
fn fresh(key: &str) -> anyhow::Result<Connection> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
        INSERT INTO players VALUES(1,'Builder');",
    )?;
    profiles::initialize(&db)?;
    crate::bootstrap::restore(&db)?;
    let seed = (0_i64..1024)
        .map(|v| (v << 32) + 17)
        .find(|seed| {
            construction(seed.cast_unsigned(), SQUARE, 2, 0, Profile::Storage)
                .is_some_and(|(bundle, _)| bundle.first() == Some(&key))
        })
        .context("missing construction outcome")?;
    db.execute("UPDATE world_state SET seed=?1", [seed])?;
    profiles::restore_inventory(&db, 17, &crate::test_registry::registry().definitions)?;
    Ok(db)
}

/// Discovers the exact mapped fixture on `db` with the production registry.
///
/// # Errors
///
/// Propagates any first-visit or persisted-record error.
fn visit(db: &mut Connection) -> anyhow::Result<Stationary> {
    let target = Container::Object {
        square: SQUARE,
        object: 2,
        index: 0,
    };
    discover(
        db,
        17,
        target,
        &crate::test_registry::registry().definitions,
    )
}

/// Checks all tool, plank and nail identities persist after rebuilding reservations.
///
/// # Errors
///
/// Propagates schema, catalog, discovery and validation errors.
///
/// # Panics
///
/// Fails on partial bundles, duplicate IDs, type loss or rerolled contents.
#[test]
fn complete_bundles_survive_restore() -> anyhow::Result<()> {
    for key in [
        "Hammer",
        "Crowbar",
        "Plank",
        "Sledgehammer",
        "Sledgehammer2",
    ] {
        let mut db = fresh(key)?;
        let first = visit(&mut db)?;
        let expected = if key == "Plank" {
            &["Plank", "Plank", "Nails", "Nails", "Nails", "Nails"][..]
        } else {
            &[key][..]
        };
        assert!(first.contents.len() >= expected.len());
        let bundle = &first.contents[first.contents.len() - expected.len()..];
        let mut identities = HashSet::new();
        for (item, key) in bundle.iter().zip(expected) {
            assert!(identities.insert(item.id()));
            assert_eq!(item.garment().kind, format!("Base.{key}"));
            assert_eq!(item.construction_tool().is_some(), *key != "Nails");
        }
        profiles::restore_inventory(&db, 17, &crate::test_registry::registry().definitions)?;
        let second = visit(&mut db)?;
        assert!(
            first
                .contents
                .iter()
                .map(Clothing::record)
                .eq(second.contents.iter().map(Clothing::record))
        );
    }
    Ok(())
}

/// Verifies failed allocation leaves no slot or identities, then moves one real tool.
///
/// # Errors
///
/// Propagates successful storage, inventory and player creation operation failures.
///
/// # Panics
///
/// Fails on partial SQL effects, duplicate transfer or lost ownership after restart.
#[test]
fn rollback_then_transfer_and_equip() -> anyhow::Result<()> {
    let mut db = fresh("Hammer")?;
    db.execute_batch(
        "CREATE TRIGGER stop_bundle BEFORE INSERT ON stationary_items
        WHEN length(NEW.record)=85 BEGIN SELECT RAISE(ABORT,'tool interrupted'); END;",
    )?;
    assert!(visit(&mut db).is_err());
    let left: i64 = db.query_row(
        "SELECT (SELECT COUNT(*) FROM temp.inventory_ids)
        + (SELECT COUNT(*) FROM stationary_containers)
        + (SELECT COUNT(*) FROM stationary_items)",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(left, 0);
    db.execute_batch("DROP TRIGGER stop_bundle")?;
    let first = visit(&mut db)?;
    let hammer = first.contents.last().unwrap();
    let defs = &crate::test_registry::registry().definitions;
    let mut editor = protocol::create::CreatePlayer::decode(include_bytes!(
        "../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    editor.worn.truncate(1);
    let position = [100.5, 200.5, 0.0];
    let original = protocol::character::initial(&editor, position, defs)?;
    let mut owner = Inventory::from_character(&original, defs)?;
    let player = PlayerId(1);
    Job {
        player,
        reset_id: 17,
        create: Some(NewPlayer::new(position, original.clone(), &owner)),
        result: tokio::sync::oneshot::channel().0,
    }
    .execute(&db)?;
    owner.insert(hammer.clone())?;
    let next = owner.to_character()?;
    replace_stationary(&mut db, player, 17, &original, &next, &first, hammer)?;
    assert!(replace_stationary(&mut db, player, 17, &original, &next, &first, hammer).is_err());
    profiles::restore_inventory(&db, 17, defs)?;
    let stored = load_character(&db, player, 17)?.unwrap();
    let mut restored = Inventory::from_character(&stored.bytes, defs)?;
    assert_eq!(restored.get(hammer.id()).unwrap().record(), hammer.record());
    assert!(restored.equip(hammer.id(), protocol::equipment::Hand::Primary)?);
    assert!(
        !visit(&mut db)?
            .contents
            .iter()
            .any(|item| item.id() == hammer.id())
    );
    Ok(())
}
