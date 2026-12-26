//! Carton persistence tests using an isolated SQLite database and a valid character.

use super::*;
use crate::profiles::{load_character, restore_inventory, save_position};

/// Known single-object carton on the upper floor.
const HOME: Address = Address {
    square: [10608, 9964, 1],
    object: 1,
};

/// Bare neighboring tile with the same insertion index.
const NEIGHBOR: Address = Address {
    square: [10609, 9964, 1],
    object: 1,
};

/// Synthetic ownership used in both movement directions.
const PACKAGE: Package = Package {
    owner: PlayerId(1),
    item: 512,
};

/// Creates an initialized empty slot, player and their saves without and with a carton.
///
/// # Errors
///
/// Propagates missing map data, incompatible character fixtures or database failures.
fn setup() -> anyhow::Result<(Connection, Vec<u8>, Vec<u8>)> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
         INSERT INTO players VALUES(1,'First'),(2,'Second');",
    )?;
    crate::profiles::initialize(&db)?;
    let (_, definitions) = crate::wardrobe::world_dictionary()?;
    let mut request = protocol::create::CreatePlayer::decode(include_bytes!(
        "../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    request.worn.truncate(1);
    let save = protocol::character::initial(&request, [10608.5, 9964.5, 1.0], &definitions)?;
    let mut inventory = Inventory::from_character(&save, &definitions)?;
    inventory.take(inventory.items().first().context("missing garment")?.id())?;
    let empty = inventory.to_character()?;
    inventory.insert(Clothing::carton(
        ItemId(PACKAGE.item),
        sprite(HOME).context("missing carton")?,
        &definitions,
    )?)?;
    db.execute(
        "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
         VALUES(1,17,0,253,10608.5,9964.5,1,?1),(2,17,0,253,10608.5,9964.5,1,?1)",
        [&empty],
    )?;
    db.execute(
        "INSERT INTO stationary_containers
           (reset_id,x,y,z,object_index,container_index,capacity,initialized)
         VALUES(17,10608,9964,1,1,0,25,1)",
        [],
    )?;
    Ok((db, empty, inventory.to_character()?))
}

/// Plans the initial pickup and placement without publishing either change.
///
/// # Errors
///
/// Propagates invalid test geometry or an unavailable package.
fn moves() -> anyhow::Result<(State, State, State)> {
    let mut layout = Layout::default();
    let base = layout.at(HOME).context("missing test carton")?;
    let held = layout.pick_up(base, PACKAGE, &[Some(0)])?;
    let placed = layout.place(held, PACKAGE, NEIGHBOR)?;
    Ok((base, held, placed))
}

/// Checks recovery, exclusive ownership, checkpoint preservation and stale revisions.
///
/// # Errors
///
/// Propagates setup, successful move and database inspection failures.
///
/// # Panics
///
/// Fails if a stale move commits, a box reappears, position changes or a reservation leaks.
#[test]
fn carton_round_trip_preserves_origin_and_version() -> anyhow::Result<()> {
    let (mut db, empty, full) = setup()?;
    let (base, held, placed) = moves()?;
    let (_, definitions) = crate::wardrobe::world_dictionary()?;
    let owner = PACKAGE.owner;
    let position = [10608.25, 9964.25, 1.0];
    save_position(&db, owner, 17, position)?;
    replace_carton(
        &mut db,
        owner,
        17,
        &empty,
        &full,
        (base, held),
        &definitions,
    )?;
    assert!(reserve(&db, 17, ItemId(PACKAGE.item)).is_err());
    restore_inventory(&db, 17, &definitions)?;
    let layout = restore_cartons(&db, 17)?;
    assert_eq!(layout.held(PACKAGE), Some(held));
    assert!(layout.at(HOME).is_none());
    assert_eq!(restore_cartons(&db, 18)?.at(HOME), Some(base));
    let rival = State {
        location: Location::Carried(Package {
            owner: PlayerId(2),
            item: 513,
        }),
        ..held
    };
    let mut second = Inventory::from_character(&empty, &definitions)?;
    second.insert(Clothing::carton(
        ItemId(513),
        sprite(HOME).unwrap(),
        &definitions,
    )?)?;
    assert!(
        replace_carton(
            &mut db,
            PlayerId(2),
            17,
            &empty,
            &second.to_character()?,
            (base, rival),
            &definitions
        )
        .is_err()
    );
    assert_eq!(load_character(&db, PlayerId(2), 17)?.unwrap().bytes, empty);
    reserve(&db, 17, ItemId(513))?;
    replace_carton(
        &mut db,
        owner,
        17,
        &full,
        &empty,
        (held, placed),
        &definitions,
    )?;
    reserve(&db, 17, ItemId(PACKAGE.item))?;
    restore_inventory(&db, 17, &definitions)?;
    let mut layout = restore_cartons(&db, 17)?;
    assert_eq!(layout.at(NEIGHBOR), Some(placed));
    assert!(layout.at(HOME).is_none());
    assert!(layout.held(PACKAGE).is_none());
    let carried = layout.pick_up(placed, PACKAGE, &[Some(0)])?;
    let home = layout.place(carried, PACKAGE, HOME)?;
    replace_carton(
        &mut db,
        owner,
        17,
        &empty,
        &full,
        (placed, carried),
        &definitions,
    )?;
    replace_carton(
        &mut db,
        owner,
        17,
        &full,
        &empty,
        (carried, home),
        &definitions,
    )?;
    assert!(
        replace_carton(
            &mut db,
            owner,
            17,
            &empty,
            &full,
            (base, held),
            &definitions
        )
        .is_err()
    );
    assert_eq!(restore_cartons(&db, 17)?.at(HOME), Some(home));
    assert_eq!(load_character(&db, owner, 17)?.unwrap().position, position);
    Ok(())
}

/// Exercises empty-slot checks, collisions, ownership and atomic rollback.
///
/// # Errors
///
/// Propagates setup, successful movement or inspection failures.
///
/// # Panics
///
/// Fails if a rejected transition changes either owner or loses a reservation.
#[test]
fn carton_move_conflicts_roll_back_both_owners() -> anyhow::Result<()> {
    let (_, definitions) = crate::wardrobe::world_dictionary()?;
    let (mut db, empty, full) = setup()?;
    let (base, held, placed) = moves()?;
    let owner = PACKAGE.owner;
    let pickup = |db: &mut Connection| {
        replace_carton(db, owner, 17, &empty, &full, (base, held), &definitions)
    };
    let place = |db: &mut Connection| {
        replace_carton(db, owner, 17, &full, &empty, (held, placed), &definitions)
    };
    let deposit = "INSERT INTO stationary_items
        (reset_id,x,y,z,object_index,container_index,item_id,record)
        VALUES(17,10608,9964,1,1,0,27,zeroblob(8))";
    db.execute("UPDATE stationary_containers SET initialized=0", [])?;
    assert!(pickup(&mut db).is_err());
    db.execute("UPDATE stationary_containers SET initialized=1", [])?;
    db.execute(deposit, [])?;
    assert!(pickup(&mut db).is_err());
    db.execute("DELETE FROM stationary_items", [])?;
    assert!(
        replace_carton(
            &mut db,
            PlayerId(2),
            17,
            &empty,
            &full,
            (base, held),
            &definitions
        )
        .is_err()
    );
    assert!(
        replace_carton(
            &mut db,
            owner,
            17,
            &empty,
            &empty,
            (base, held),
            &definitions
        )
        .is_err()
    );
    reserve(&db, 17, ItemId(PACKAGE.item))?;
    assert!(pickup(&mut db).is_err());
    assert_eq!(load_character(&db, owner, 17)?.unwrap().bytes, empty);
    assert_eq!(restore_cartons(&db, 17)?.at(HOME), Some(base));
    db.execute("DELETE FROM temp.inventory_ids", [])?;
    pickup(&mut db)?;
    assert!(db.execute(deposit, []).is_err());
    db.execute(
        "INSERT INTO floor_drops(reset_id,item_id,x,y,z,record,body)
         VALUES(17,29,10609,9964,1,zeroblob(8),zeroblob(64))",
        [],
    )?;
    assert!(place(&mut db).is_err());
    db.execute_batch(
        "DELETE FROM floor_drops;
         CREATE TRIGGER fail_placement BEFORE UPDATE ON cartons
         BEGIN SELECT RAISE(ABORT,'blocked carton update'); END;",
    )?;
    assert!(
        place(&mut db)
            .unwrap_err()
            .to_string()
            .contains("blocked carton update")
    );
    assert_eq!(restore_cartons(&db, 17)?.held(PACKAGE), Some(held));
    assert_eq!(load_character(&db, owner, 17)?.unwrap().bytes, full);
    assert!(reserve(&db, 17, ItemId(PACKAGE.item)).is_err());
    db.execute_batch("DROP TRIGGER fail_placement")?;
    place(&mut db)?;
    db.execute(deposit, [])?;
    assert_eq!(restore_cartons(&db, 17)?.at(NEIGHBOR), Some(placed));
    Ok(())
}

/// Rejects misplaced inventory links, extra slots and collisions during startup.
///
/// # Errors
///
/// Propagates fixture setup, authorized movement or database editing failures.
///
/// # Panics
///
/// Fails when an inconsistent layout can be published or a valid one gets lost.
#[test]
fn carton_recovery_checks_identity_and_active_tile() -> anyhow::Result<()> {
    let (mut db, empty, full) = setup()?;
    let (_, definitions) = crate::wardrobe::world_dictionary()?;
    let (base, held, placed) = moves()?;
    let owner = PACKAGE.owner;
    replace_carton(
        &mut db,
        owner,
        17,
        &empty,
        &full,
        (base, held),
        &definitions,
    )?;
    db.execute("UPDATE cartons SET owner_id=2", [])?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    db.execute("UPDATE cartons SET owner_id=1", [])?;
    assert!(reserve(&db, 17, ItemId(PACKAGE.item)).is_err());
    replace_carton(
        &mut db,
        owner,
        17,
        &full,
        &empty,
        (held, placed),
        &definitions,
    )?;
    assert!(
        db.execute(
            "INSERT INTO stationary_containers
           (reset_id,x,y,z,object_index,container_index,capacity,initialized)
         VALUES(17,10609,9964,1,1,0,25,1)",
            [],
        )
        .is_err()
    );
    db.execute(
        "INSERT INTO floor_drops(reset_id,item_id,x,y,z,record,body)
         VALUES(17,29,10609,9964,1,zeroblob(8),zeroblob(64))",
        [],
    )?;
    assert!(restore_cartons(&db, 17).is_err());
    db.execute("UPDATE floor_drops SET x=10608", [])?;
    assert!(restore_cartons(&db, 17).is_err());
    db.execute_batch(
        "DELETE FROM floor_drops;
         INSERT INTO stationary_containers
           (reset_id,x,y,z,object_index,container_index,capacity,initialized)
         VALUES(17,100,200,1,1,1,25,1);
         UPDATE stationary_containers SET x=10608, y=9964 WHERE container_index=1;",
    )?;
    assert!(restore_cartons(&db, 17).is_err());
    db.execute(
        "DELETE FROM stationary_containers WHERE container_index=1",
        [],
    )?;
    assert_eq!(restore_cartons(&db, 17)?.at(NEIGHBOR), Some(placed));
    Ok(())
}
