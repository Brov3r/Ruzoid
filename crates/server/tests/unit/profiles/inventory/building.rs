//! Construction storage consistency across physical squares and player saves.

use super::*;
use crate::profiles::{self, Job, NewPlayer, load_character, save_position};
use protocol::{character::Clothing, equipment::Hand};

/// Door at the east edge of the floor where a plank is installed.
const BOARD: Record = Record {
    host: [10772, 10270, 0],
    index: 3,
    north: false,
    shape: Shape::Boards {
        opposite: true,
        planks: [1000, 0, 0, 0],
    },
};

/// Indexed west wall with enough space on both sides to rebuild it.
const WALL: Record = Record {
    host: [10676, 10314, 0],
    index: 1,
    north: false,
    shape: Shape::Removed,
};

/// Saves a character with hammer, plank, two nails and `extra` ID/key pairs.
///
/// # Errors
///
/// Propagates fixture, definition, equipment, creation and database errors.
///
/// # Panics
///
/// Fails if the fixture no longer supplies an initial garment.
fn setup(extra: &[(i32, &str)]) -> anyhow::Result<(Connection, Inventory)> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
        INSERT INTO players VALUES(1,'First');",
    )?;
    profiles::initialize(&db)?;
    load(&db, 17)?;
    let definitions = &crate::test_registry::registry().definitions;
    let mut request = protocol::create::CreatePlayer::decode(include_bytes!(
        "../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    request.worn.truncate(1);
    let position = [100.5, 200.5, 1.0];
    let save = protocol::character::initial(&request, position, definitions)?;
    let mut inventory = Inventory::from_character(&save, definitions)?;
    inventory.take(inventory.items()[0].id())?;
    for (id, key) in [
        (99, "Hammer"),
        (100, "Plank"),
        (101, "Nails"),
        (102, "Nails"),
    ]
    .into_iter()
    .chain(extra.iter().copied())
    {
        inventory.insert(Clothing::loot(ItemId(id), key, definitions)?)?;
    }
    inventory.equip(ItemId(99), Hand::Primary)?;
    inventory.equip(ItemId(100), Hand::Secondary)?;
    Job {
        player: PlayerId(1),
        reset_id: 17,
        create: Some(NewPlayer::new(
            position,
            inventory.to_character()?,
            &inventory,
        )),
        result: tokio::sync::oneshot::channel().0,
    }
    .execute(&db)?;
    Ok((db, inventory))
}

/// Stages one plank and two nails from `previous` on the far side of the door.
///
/// # Errors
///
/// Rejects a missing ingredient or a failed inventory update.
fn install(previous: &Inventory) -> anyhow::Result<(Edit, Inventory)> {
    let edit = Edit {
        before: None,
        after: Some(BOARD),
        consumed: vec![ItemId(100), ItemId(101), ItemId(102)],
        returned: None,
    };
    let next = spend(previous, &edit.consumed)?;
    Ok((edit, next))
}

/// Removes `consumed` from a copy of `previous`.
///
/// # Errors
///
/// Rejects missing or unavailable materials.
fn spend(previous: &Inventory, consumed: &[ItemId]) -> anyhow::Result<Inventory> {
    let mut next = previous.clone();
    for &id in consumed {
        next.take(id)?;
    }
    Ok(next)
}

/// Counts all live reservations for the test world on `db`.
///
/// # Errors
///
/// Propagates SQL failures.
fn reservations(db: &Connection) -> anyhow::Result<i64> {
    Ok(db.query_row(
        "SELECT count(*) FROM temp.inventory_ids WHERE reset_id=17",
        [],
        |row| row.get(0),
    )?)
}

/// Verifies placement, reloading, stale retries and an atomic refund.
///
/// # Errors
///
/// Propagates setup, storage and inventory errors.
///
/// # Panics
///
/// Fails on cross-reset leakage, relocation, a duplicate ID or partial writes.
#[test]
fn boards_and_refund() -> anyhow::Result<()> {
    let (mut db, previous) = setup(&[])?;
    let (edit, next) = install(&previous)?;
    let player = PlayerId(1);
    let moved = [110.5, 202.0, 1.0];
    save_position(&db, player, 17, moved)?;
    edit.commit(&mut db, player, 17, &previous, &next)?;
    assert_eq!(next.hand_ids(), [Some(ItemId(99)), None]);
    assert_eq!(load(&db, 17)?, [BOARD]);
    assert!(load(&db, 18)?.is_empty());
    let row: [i32; 3] = db.query_row("SELECT x,y,z FROM building_edits", [], |row| {
        Ok([row.get(0)?, row.get(1)?, row.get(2)?])
    })?;
    assert_eq!(row, [10771, 10270, 0]);
    let saved = load_character(&db, player, 17)?.unwrap();
    assert_eq!(saved.position, moved);
    assert_eq!(reservations(&db)?, 1);
    assert!(edit.commit(&mut db, player, 17, &previous, &next).is_err());

    let board_id = ItemId(104);
    let mut refunded = next.clone();
    refunded.insert(Clothing::loot(
        board_id,
        "Plank",
        &crate::test_registry::registry().definitions,
    )?)?;
    let remove = Edit {
        before: Some(BOARD),
        after: None,
        consumed: vec![],
        returned: Some(board_id),
    };
    reserve(&db, 17, board_id)?;
    assert!(
        remove
            .commit(&mut db, player, 17, &next, &refunded)
            .is_err()
    );
    assert_eq!(load(&db, 17)?, [BOARD]);
    assert_eq!(load_character(&db, player, 17)?.unwrap().bytes, saved.bytes);
    db.execute(
        "DELETE FROM temp.inventory_ids WHERE reset_id=17 AND item_id=104",
        [],
    )?;
    remove.commit(&mut db, player, 17, &next, &refunded)?;
    assert!(load(&db, 17)?.is_empty());
    assert_eq!(reservations(&db)?, 2);
    let stored = load_character(&db, player, 17)?.unwrap();
    assert_eq!(stored.position, moved);
    let reloaded =
        Inventory::from_character(&stored.bytes, &crate::test_registry::registry().definitions)?;
    assert_eq!(reloaded.get(board_id).unwrap().garment().kind, "Base.Plank");
    Ok(())
}

/// Rejects extra inventory effects and rolls back a missing final reservation.
///
/// # Errors
///
/// Propagates unexpected fixture or storage failures.
///
/// # Panics
///
/// Fails if an invalid spend removes a previous item or publishes a board.
#[test]
fn conflicting_materials() -> anyhow::Result<()> {
    let (mut db, previous) = setup(&[])?;
    let (mut edit, next) = install(&previous)?;
    let player = PlayerId(1);
    let mut altered = next.clone();
    altered.take(ItemId(99))?;
    assert!(
        edit.commit(&mut db, player, 17, &previous, &altered)
            .is_err()
    );
    edit.consumed.push(ItemId(101));
    assert!(edit.commit(&mut db, player, 17, &previous, &next).is_err());
    edit.consumed.pop();
    db.execute(
        "DELETE FROM temp.inventory_ids WHERE reset_id=17 AND item_id=102",
        [],
    )?;
    assert!(edit.commit(&mut db, player, 17, &previous, &next).is_err());
    assert_eq!(reservations(&db)?, 3);
    assert!(load(&db, 17)?.is_empty());
    assert_eq!(
        load_character(&db, player, 17)?.unwrap().bytes,
        previous.to_character()?
    );
    Ok(())
}

/// Verifies wall replacement, both snapshot guards and corrupt row rejection.
///
/// # Errors
///
/// Propagates unexpected fixture or storage failures.
///
/// # Panics
///
/// Fails if an invalid transition replaces the wall or hides corruption.
#[test]
fn wall_snapshots() -> anyhow::Result<()> {
    let (mut db, inventory) = setup(&[
        (103, "Plank"),
        (104, "Plank"),
        (105, "Plank"),
        (106, "Nails"),
        (107, "Nails"),
        (108, "Nails"),
        (109, "Nails"),
    ])?;
    let player = PlayerId(1);
    let demolish = Edit {
        before: None,
        after: Some(WALL),
        consumed: vec![],
        returned: None,
    };
    demolish.commit(&mut db, player, 17, &inventory, &inventory)?;
    assert_eq!(load(&db, 17)?, [WALL]);
    let frame = Record {
        shape: Shape::Wall {
            level: 0,
            health: 90,
        },
        ..WALL
    };
    let mut build = Edit {
        before: Some(WALL),
        after: Some(frame),
        consumed: vec![],
        returned: None,
    };
    assert!(
        build
            .commit(&mut db, player, 17, &inventory, &inventory)
            .is_err()
    );
    build.consumed = (100..=103).map(ItemId).collect();
    let mut stale = inventory.clone();
    stale.take(ItemId(99))?;
    let stale_next = spend(&stale, &build.consumed)?;
    assert!(
        build
            .commit(&mut db, player, 17, &stale, &stale_next)
            .is_err()
    );
    assert_eq!(load(&db, 17)?, [WALL]);
    let framed = spend(&inventory, &build.consumed)?;
    build.commit(&mut db, player, 17, &inventory, &framed)?;
    assert!(
        build
            .commit(&mut db, player, 17, &inventory, &framed)
            .is_err()
    );
    assert_eq!(load(&db, 17)?, [frame]);
    let upgraded = Record {
        shape: Shape::Wall {
            level: 3,
            health: 770,
        },
        ..frame
    };
    let upgrade = Edit {
        before: Some(frame),
        after: Some(upgraded),
        consumed: (104..=109).map(ItemId).collect(),
        returned: None,
    };
    let finished = spend(&framed, &upgrade.consumed)?;
    upgrade.commit(&mut db, player, 17, &framed, &finished)?;
    assert_eq!(load(&db, 17)?, [upgraded]);
    assert_eq!(reservations(&db)?, 1);
    let restore = Edit {
        before: Some(upgraded),
        after: None,
        consumed: vec![],
        returned: None,
    };
    assert!(
        restore
            .commit(&mut db, player, 17, &finished, &finished)
            .is_err()
    );
    db.execute(
        "UPDATE building_edits SET first_board=1000 WHERE reset_id=17",
        [],
    )?;
    assert!(load(&db, 17).is_err());
    assert!(load(&db, 18)?.is_empty());
    Ok(())
}

/// Checks stack order, exact plank and nail counts and the single refund rule.
///
/// # Errors
///
/// Propagates fixture and database errors.
///
/// # Panics
///
/// Fails if a transaction rewrites earlier planks, skips a slot or invents a refund.
#[test]
fn board_stack_guards() -> anyhow::Result<()> {
    let (mut db, previous) = setup(&[(103, "Plank"), (104, "Nails"), (105, "Nails")])?;
    let player = PlayerId(1);
    let (first, next) = install(&previous)?;
    let wrong = Edit {
        consumed: vec![ItemId(100), ItemId(103), ItemId(101)],
        ..first
    };
    let wrong_save = spend(&previous, &wrong.consumed)?;
    assert!(
        wrong
            .commit(&mut db, player, 17, &previous, &wrong_save)
            .is_err()
    );
    first.commit(&mut db, player, 17, &previous, &next)?;
    let stack = |planks| Record {
        shape: Shape::Boards {
            opposite: true,
            planks,
        },
        ..BOARD
    };
    let mut append = Edit {
        before: Some(BOARD),
        after: Some(stack([1100, 1100, 0, 0])),
        consumed: (103..=105).map(ItemId).collect(),
        returned: None,
    };
    let paid = spend(&next, &append.consumed)?;
    assert!(append.commit(&mut db, player, 17, &next, &paid).is_err());
    append.after = Some(stack([1000, 1100, 1100, 0]));
    assert!(append.commit(&mut db, player, 17, &next, &paid).is_err());
    append.after = Some(stack([1000, 1100, 0, 0]));
    append.commit(&mut db, player, 17, &next, &paid)?;
    let remove = Edit {
        before: append.after,
        after: Some(BOARD),
        consumed: vec![],
        returned: None,
    };
    assert!(remove.commit(&mut db, player, 17, &paid, &paid).is_err());
    let id = ItemId(115);
    let mut refunded = paid.clone();
    refunded.insert(Clothing::loot(
        id,
        "Plank",
        &crate::test_registry::registry().definitions,
    )?)?;
    let invalid = Edit {
        before: None,
        after: Some(WALL),
        consumed: vec![],
        returned: Some(id),
    };
    assert!(
        invalid
            .commit(&mut db, player, 17, &paid, &refunded)
            .is_err()
    );
    let refund = Edit {
        returned: Some(id),
        ..remove
    };
    refund.commit(&mut db, player, 17, &paid, &refunded)?;
    assert_eq!(load(&db, 17)?, [BOARD]);
    Ok(())
}
