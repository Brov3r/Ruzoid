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
                bytes: vec![4; 64]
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
