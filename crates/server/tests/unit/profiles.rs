//! Account and world isolation for primary character saves.
use super::*;

/// Returns a single database operation for `player` in `world` with optional `new` save.
fn job(player: i64, world: i32, new: Option<NewPlayer>) -> Job {
    Job {
        player: PlayerId(player),
        reset_id: world,
        create: new,
        result: oneshot::channel().0,
    }
}

/// Checks that two accounts cannot receive the same generated item identities.
///
/// # Errors
///
/// Propagates setup, creation and retrieval failures outside the conflict.
///
/// # Panics
///
/// Fails if a collision replaces a character or blocks another world's creation.
#[test]
fn creation_rejects_duplicate_instances_in_one_world() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
         INSERT INTO players VALUES(1,'First'),(2,'Second');",
    )?;
    initialize(&db)?;
    let (_, definitions) = crate::wardrobe::starter()?;
    let request = protocol::create::CreatePlayer::decode(include_bytes!(
        "../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    let position = [100.5, 200.5, 1.0];
    let bytes = character::initial(&request, position, &definitions)?;
    let inventory = character::Inventory::from_character(&bytes, &definitions)?;
    let create = |id, reset| {
        job(
            id,
            reset,
            Some(NewPlayer::new(position, bytes.clone(), &inventory)),
        )
        .execute(&db)
    };
    create(1, 17)?;
    assert!(restore_inventory(&db, 17, &definitions)?.is_empty());
    assert!(create(2, 17).is_err());
    assert!(load_character(&db, PlayerId(2), 17)?.is_none());
    assert_eq!(load_character(&db, PlayerId(1), 17)?.unwrap().bytes, bytes);
    create(2, 18)?;
    db.execute(
        "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
         SELECT 2,reset_id,slot,version,x,y,z,character FROM characters WHERE reset_id=17",
        [],
    )?;
    assert!(restore_inventory(&db, 17, &definitions).is_err());
    assert_eq!(load_character(&db, PlayerId(2), 17)?.unwrap().bytes, bytes);
    Ok(())
}

/// Persists the generated save verbatim, resists duplicate creates and scopes reads.
///
/// # Errors
///
/// Propagates storage and decoding errors.
///
/// # Panics
///
/// Fails on data loss, cross-world or cross-player exposure or a replaced save.
#[test]
fn scoped_character() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
        CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
        INSERT INTO players VALUES(1,'First'),(2,'Second');",
    )?;
    initialize(&db)?;
    let position = [10.5f32, 11.5, 0.0];
    let mut bytes = vec![0; 10];
    for coord in position {
        bytes.extend(coord.to_be_bytes());
    }
    bytes.resize(3540, 42);
    let insert = job(
        1,
        17,
        Some(NewPlayer {
            position,
            bytes: bytes.clone(),
            items: Vec::new(),
        }),
    );
    let Answer::Created(created) = insert.execute(&db)? else {
        panic!()
    };
    assert_eq!(&created[4..], bytes);
    initialize(&db)?;
    assert!(
        job(
            1,
            17,
            Some(NewPlayer {
                position,
                bytes: vec![4; 64],
                items: Vec::new(),
            })
        )
        .execute(&db)
        .is_err()
    );
    let Answer::Profile {
        packet,
        present: true,
    } = job(1, 17, None).execute(&db)?
    else {
        panic!()
    };
    assert!(
        Reply::decode(&packet)?
            == Reply::Present {
                position,
                name: "First",
                character: &bytes
            }
    );
    for request in [job(2, 17, None), job(1, 18, None)] {
        let Answer::Profile {
            packet,
            present: false,
        } = request.execute(&db)?
        else {
            panic!()
        };
        assert_eq!(
            packet,
            include_bytes!("../../../protocol/tests/fixtures/absent-zero.bin")
        );
    }
    db.execute_batch("UPDATE characters SET x=5")?;
    assert!(job(1, 17, None).execute(&db).is_err());
    Ok(())
}

/// Returns an in-memory store and the original save shared by three distinct rows.
///
/// The sanitized A672 header includes the position, direction and descriptor flag.
/// The tail contains opaque binary data that must survive each position update.
///
/// # Errors
///
/// Propagates schema, creation and insertion failures.
///
/// # Panics
///
/// Fails if the fixture no longer contains the four-byte game header.
fn position_store() -> anyhow::Result<(Connection, Vec<u8>)> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
        CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
        INSERT INTO players VALUES(1,'First'),(2,'Second');",
    )?;
    initialize(&db)?;
    let mut bytes =
        include_bytes!("../../../protocol/tests/fixtures/created-header.bin")[4..].to_vec();
    bytes.resize(3540, 0xff);
    for (player, world) in [(1, 17), (1, 18), (2, 17)] {
        job(
            player,
            world,
            Some(NewPlayer {
                position: [100.5, 200.5, 1.0],
                bytes: bytes.clone(),
                items: Vec::new(),
            }),
        )
        .execute(&db)?;
    }
    Ok((db, bytes))
}

/// Verifies that storage detects a coordinate discrepancy smaller than one binary32 step.
///
/// # Errors
///
/// Propagates test setup and database failures.
///
/// # Panics
///
/// Fails if a damaged coordinate rounds back to the original position on lookup.
#[test]
fn corrupt_coordinate_precision() -> anyhow::Result<()> {
    let (db, _) = position_store()?;
    db.execute_batch("UPDATE characters SET x=100.50000001")?;
    assert!(job(1, 17, None).execute(&db).is_err());
    Ok(())
}

/// Checks the reloaded profile and all opaque bytes after two position checkpoints.
///
/// # Errors
///
/// Propagates storage and decoding errors.
///
/// # Panics
///
/// Fails if another character changes, a coordinate is stale or binary data is lost.
#[test]
fn scoped_position_checkpoints() -> anyhow::Result<()> {
    let (db, original) = position_store()?;
    for next in [[0.0, 65535.75, -32.0], [350.25, 120.125, 31.0]] {
        save_position(&db, PlayerId(1), 17, next)?;
        let mut expected = original.clone();
        expected[10..22].copy_from_slice(next.map(f32::to_be_bytes).as_flattened());
        let Answer::Profile {
            packet,
            present: true,
        } = job(1, 17, None).execute(&db)?
        else {
            panic!()
        };
        assert!(
            Reply::decode(&packet)?
                == Reply::Present {
                    position: next,
                    name: "First",
                    character: &expected
                }
        );
    }
    let unchanged: i64 = db.query_row(
        "SELECT count(*) FROM characters WHERE (player_id<>1 OR reset_id<>17)
        AND x=100.5 AND y=200.5 AND z=1 AND character=?1",
        [original],
        |r| r.get(0),
    )?;
    assert_eq!(unchanged, 2);
    Ok(())
}

/// Requires invalid checkpoints and missing or corrupt saves to leave the database intact.
///
/// # Errors
///
/// Propagates test setup, corruption injection and database failures.
///
/// # Panics
///
/// Fails if a rejected operation writes a row or conceals damaged data.
#[test]
fn rejected_position_checkpoints() -> anyhow::Result<()> {
    let (db, _) = position_store()?;
    let before = db.total_changes();
    let next = [5.0, 7.0, 0.0];
    assert!(save_position(&db, PlayerId(2), 18, next).is_err());
    for invalid in [
        [-1.0, 0.0, 0.0],
        [0.0, 65536.0, 0.0],
        [0.0, 0.0, -32.5],
        [0.0, 0.0, 31.5],
        [f32::NAN, 1.0, 0.0],
        [1.0, f32::INFINITY, 0.0],
    ] {
        assert!(save_position(&db, PlayerId(1), 17, invalid).is_err());
    }
    assert_eq!(before, db.total_changes());
    for damage in [
        "UPDATE characters SET version=252",
        "UPDATE characters SET x=100.50000001",
        "UPDATE characters SET z=3",
        "UPDATE characters SET character=zeroblob(21)",
        "UPDATE characters SET character=zeroblob(32769)",
        "UPDATE characters SET x=0, y=0, z=0, character=zeroblob(3540)",
    ] {
        let (db, _) = position_store()?;
        db.execute_batch("PRAGMA ignore_check_constraints=ON")?;
        db.execute_batch(damage)?;
        let before = db.total_changes();
        assert!(save_position(&db, PlayerId(1), 17, next).is_err());
        assert_eq!(before, db.total_changes());
    }
    Ok(())
}

/// Preserves a concurrent change even when all original coordinates still match.
///
/// # Errors
///
/// Propagates setup, lookup and database failures.
///
/// # Panics
///
/// Fails if a stale snapshot overwrites a newer facing direction.
#[test]
fn stale_position_checkpoint() -> anyhow::Result<()> {
    let (db, mut newer) = position_store()?;
    let player = PlayerId(1);
    let stored = load_character(&db, player, 17)?.context("missing initial character")?;
    newer[22..26].copy_from_slice(&3i32.to_be_bytes());
    db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1 AND reset_id=17 AND slot=0",
        [&newer],
    )?;
    assert!(update_position(&db, player, 17, &stored, [2.0, 3.0, 0.0]).is_err());
    let current = load_character(&db, player, 17)?.context("missing updated character")?;
    assert_eq!(current.bytes, newer);
    Ok(())
}
