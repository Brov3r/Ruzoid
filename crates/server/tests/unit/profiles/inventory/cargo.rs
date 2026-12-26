//! Atomic vehicle cargo movement, world recovery and identity checks.

use super::*;
use crate::vehicles::sedan;
use protocol::objects::VehicleId;
use world::vehicles::geometry::MULDRAUGH_POSITION;

/// Rebuilds the normal reservations and restores the installed sedan on `db`.
///
/// Reads the test world with `definitions` and returns its installed vehicle.
///
/// # Errors
///
/// Propagates an incompatible world, occupied parking space or missing bindings.
fn restart(db: &Connection, definitions: &Definitions) -> anyhow::Result<sedan::Saved> {
    restore_inventory(db, 17, definitions)?;
    let registry = crate::test_registry::registry();
    let fleet = crate::vehicles::load(db, 17, registry.vehicles.clone())?;
    let bindings = sedan::bindings(registry.dictionary().items)?;
    sedan::load(db, 17, &fleet, &bindings, Some(MULDRAUGH_POSITION))?.context("missing test sedan")
}

/// Checks that one-time loot cannot claim the installed car's item range.
///
/// # Errors
///
/// Propagates an unexpected installation, reservation or seed conflict.
///
/// # Panics
///
/// Fails if seeding changes a vehicle identity or uses one of its part IDs.
#[test]
fn cargo_parts_precede_new_stationary_loot() -> anyhow::Result<()> {
    let (db, definitions, _) = packed_inventory()?;
    let car = restart(&db, &definitions)?;
    assert_eq!(car.first, ItemId(1));
    db.execute(
        "INSERT INTO stationary_containers
         (reset_id,x,y,z,object_index,container_index,capacity,initial_item)
         VALUES(17,100,200,1,7,0,1,'Base.Bag_Schoolbag')",
        [],
    )?;
    assert_eq!(restart(&db, &definitions)?, car);
    let slots = stationary_containers(&db, 17, &definitions)?;
    assert_eq!(
        slots[0].contents[0].id().0,
        car.first.0 + protocol::vehicles::car::ITEM_SPAN
    );
    Ok(())
}

/// Checks a nested deposit, recovery, failed withdrawal and successful new owner.
///
/// # Errors
///
/// Propagates unexpected registration, transfer, storage or restart errors.
///
/// # Panics
///
/// Fails on duplicated ownership, partial commit, lost movement or nested content.
#[test]
fn cargo_tree_moves_once_between_characters() -> anyhow::Result<()> {
    let (mut db, definitions, mut inventory) = packed_inventory()?;
    let first = PlayerId(1);
    let second = PlayerId(2);
    inventory.set_worn(ItemId(1), true)?;
    creation(first, &inventory)?.execute(&db)?;
    let previous = inventory.to_character()?;
    let tree = inventory.take(ItemId(1))?;
    let empty = inventory.to_character()?;
    creation(second, &inventory)?.execute(&db)?;
    let car = restart(&db, &definitions)?;
    let contents = |db: &Connection| cargo_items(db, 17, car.id, &definitions);
    assert!(contents(&db)?.iter().all(Vec::is_empty));
    let position = [110.5, 202.0, 1.0];
    save_position(&db, first, 17, position)?;
    let target = Cargo {
        vehicle: car.id,
        part: 1,
        deposit: true,
        definitions: &definitions,
    };
    let put = |db: &mut Connection, dest, item| {
        replace_cargo(db, first, 17, &previous, &empty, dest, item)
    };
    for bad in [
        Cargo { part: 0, ..target },
        Cargo { part: 7, ..target },
        Cargo {
            vehicle: VehicleId(30001),
            ..target
        },
        Cargo {
            deposit: false,
            ..target
        },
    ] {
        assert!(put(&mut db, bad, &tree).is_err());
    }
    let impostor = Clothing::schoolbag(ItemId(1), &definitions)?;
    assert!(put(&mut db, target, &impostor).is_err());
    let mut additional = inventory.clone();
    additional.insert(Clothing::schoolbag(ItemId(70), &definitions)?)?;
    assert!(
        replace_cargo(
            &mut db,
            first,
            17,
            &previous,
            &additional.to_character()?,
            target,
            &tree,
        )
        .is_err()
    );
    assert!(contents(&db)?.iter().all(Vec::is_empty));
    put(&mut db, target, &tree)?;
    assert!(put(&mut db, target, &tree).is_err());
    assert_eq!(restart(&db, &definitions)?, car);
    let loaded = contents(&db)?;
    assert_eq!(loaded[0].len(), 1);
    assert_eq!(loaded[0][0].record(), tree.record());
    assert_eq!(loaded[0][0].ids().count(), 3);
    assert!(loaded[1..].iter().all(Vec::is_empty));
    assert_eq!(load_character(&db, first, 17)?.unwrap().position, position);
    inventory.insert(tree.clone())?;
    let received = inventory.to_character()?;
    let take = |db: &mut Connection, part| {
        replace_cargo(
            db,
            second,
            17,
            &empty,
            &received,
            Cargo {
                part,
                deposit: false,
                ..target
            },
            &tree,
        )
    };
    assert!(take(&mut db, 2).is_err());
    db.execute("UPDATE vehicle_cargo SET record=?1", [impostor.record()])?;
    assert!(take(&mut db, 1).is_err());
    db.execute("UPDATE vehicle_cargo SET record=?1", [tree.record()])?;
    db.execute_batch(
        "CREATE TRIGGER reject_cargo BEFORE DELETE ON vehicle_cargo
        BEGIN SELECT RAISE(ABORT,'cargo blocked'); END;",
    )?;
    assert!(
        take(&mut db, 1)
            .unwrap_err()
            .to_string()
            .contains("cargo blocked")
    );
    assert_eq!(load_character(&db, second, 17)?.unwrap().bytes, empty);
    assert_eq!(contents(&db)?[0][0].record(), tree.record());
    db.execute_batch("DROP TRIGGER reject_cargo")?;
    take(&mut db, 1)?;
    assert!(take(&mut db, 1).is_err());
    assert_eq!(restart(&db, &definitions)?, car);
    assert_eq!(load_character(&db, second, 17)?.unwrap().bytes, received);
    assert!(contents(&db)?.iter().all(Vec::is_empty));
    Ok(())
}

/// Inserts a direct `item` under `vehicle` and `part` to test recovery on `db`.
///
/// # Errors
///
/// Propagates violations of the persistent schema or database errors.
fn seed(db: &Connection, vehicle: VehicleId, part: i16, item: &Clothing) -> anyhow::Result<()> {
    db.execute(
        "INSERT INTO vehicle_cargo(reset_id,vehicle_id,part,item_id,record)
                VALUES(17,?1,?2,?3,?4)",
        params![vehicle.0, part, item.id().0, item.record()],
    )?;
    Ok(())
}

/// Verifies that one additional tree cannot exceed the full vehicle envelope.
///
/// # Errors
///
/// Propagates an unexpected setup, installation or loading failure.
///
/// # Panics
///
/// Fails if the fixture fills a slot before exhausting the aggregate byte
/// budget, if the character loses the rejected tree, or recovery accepts it.
#[test]
fn cargo_full_update_budget_is_atomic() -> anyhow::Result<()> {
    let (mut db, definitions, mut empty) = packed_inventory()?;
    empty.take(ItemId(1))?;
    let tree = |first: i32| -> anyhow::Result<Clothing> {
        let mut inventory = empty.clone();
        for id in first..first + 3 {
            inventory.insert(Clothing::schoolbag(ItemId(id), &definitions)?)?;
        }
        inventory.move_to_bag(ItemId(first), ItemId(first + 2))?;
        inventory.move_to_bag(ItemId(first), ItemId(first + 1))?;
        Ok(inventory.take(ItemId(first))?)
    };
    let owner = PlayerId(1);
    let moved = tree(100)?;
    let mut previous = empty.clone();
    previous.insert(moved.clone())?;
    creation(owner, &previous)?.execute(&db)?;
    let car = restart(&db, &definitions)?;
    let count = protocol::vehicles::car::MAX_CARGO_BYTES / (8 + moved.record().len());
    assert!((1..6 * 32).contains(&count));
    for ordinal in 0..count {
        let part = i16::try_from(ordinal % 6 + 1)?;
        seed(&db, car.id, part, &tree(200 + i32::try_from(ordinal * 3)?)?)?;
    }
    assert_eq!(restart(&db, &definitions)?, car);
    let target = Cargo {
        vehicle: car.id,
        part: i16::try_from(count % 6 + 1)?,
        deposit: true,
        definitions: &definitions,
    };
    let before = previous.to_character()?;
    let attempted = replace_cargo(
        &mut db,
        owner,
        17,
        &before,
        &empty.to_character()?,
        target,
        &moved,
    );
    assert!(
        attempted
            .unwrap_err()
            .to_string()
            .contains("transfer conflict")
    );
    assert_eq!(load_character(&db, owner, 17)?.unwrap().bytes, before);
    let contents = cargo_items(&db, 17, car.id, &definitions)?;
    assert_eq!(contents.iter().map(Vec::len).sum::<usize>(), count);
    seed(&db, car.id, target.part, &moved)?;
    assert!(cargo_items(&db, 17, car.id, &definitions).is_err());
    Ok(())
}

/// Verifies root order and reset-local recovery through all six installed parts.
///
/// # Errors
///
/// Propagates unexpected identity allocation, setup or recovery errors.
///
/// # Panics
///
/// Fails on cross-reset leakage, missed container limits, overlap with an
/// installed component, duplicate descendants or mismatched item IDs.
#[test]
fn cargo_recovery_checks_all_six_parts() -> anyhow::Result<()> {
    let (db, definitions, inventory) = packed_inventory()?;
    for id in inventory.ids() {
        reserve(&db, 17, id)?;
    }
    let registry = crate::test_registry::registry();
    let fleet = crate::vehicles::load(&db, 17, registry.vehicles.clone())?;
    let bindings = sedan::bindings(registry.dictionary().items)?;
    let car = sedan::load(&db, 17, &fleet, &bindings, Some(MULDRAUGH_POSITION))?.unwrap();
    let tree = &inventory.items()[0];
    seed(&db, car.id, 1, tree)?;
    assert!(seed(&db, car.id, 3, tree).is_err());
    for part in 2..=6 {
        for id in [102 - i32::from(part), 200 + i32::from(part)] {
            let item = Clothing::schoolbag(ItemId(id), &definitions)?;
            seed(&db, car.id, part, &item)?;
        }
    }
    assert_eq!(restart(&db, &definitions)?, car);
    let saved = cargo_items(&db, 17, car.id, &definitions)?;
    for part in 2..=6 {
        let part_id = i32::try_from(part)?;
        let ids = saved[part - 1]
            .iter()
            .map(|item| item.id().0)
            .collect::<Vec<_>>();
        assert_eq!(ids, [102 - part_id, 200 + part_id]);
    }
    restore_inventory(&db, 18, &definitions)?;
    assert!(reserve(&db, 18, tree.id()).is_ok());
    assert!(reserve(&db, 17, ItemId(3)).is_err());
    let descendant = Clothing::schoolbag(ItemId(3), &definitions)?;
    seed(&db, car.id, 6, &descendant)?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    db.execute("DELETE FROM vehicle_cargo WHERE item_id=3", [])?;
    let component = Clothing::schoolbag(car.first, &definitions)?;
    seed(&db, car.id, 6, &component)?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    db.execute("DELETE FROM vehicle_cargo WHERE item_id=?1", [car.first.0])?;
    db.execute("UPDATE vehicle_cargo SET item_id=999 WHERE part=1", [])?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    db.execute(
        "UPDATE vehicle_cargo SET item_id=1, vehicle_id=30001 WHERE part=1",
        [],
    )?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    db.execute(
        "UPDATE vehicle_cargo SET vehicle_id=?1 WHERE part=1",
        [car.id.0],
    )?;
    for id in 300..331 {
        seed(
            &db,
            car.id,
            6,
            &Clothing::schoolbag(ItemId(id), &definitions)?,
        )?;
    }
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    Ok(())
}
