//! Real ordinary door reports through the world owner, worker and reliable delivery.

use super::*;

/// Closed half of the two unordered reports in the solo transfer.
const CLOSED: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../protocol/tests/fixtures/services/197-solo-375-closed.bin"
));
/// Opening report for the same object and player.
const OPEN: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../protocol/tests/fixtures/services/197-solo-375-open.bin"
));

/// Installs one enabled door, a locked neighbor and two admitted players.
///
/// # Errors
///
/// Propagates fixture, SQL, restore or observer introduction failure.
///
/// # Panics
///
/// Requires the observer to see the current generation of player four.
fn setup() -> anyhow::Result<(Scene, Viewer)> {
    let (mut scene, mut peer) = room()?;
    scene.db.execute_batch(
        "INSERT INTO door_states VALUES(17,10768,10267,3,0,0,0,-1);
         INSERT INTO door_states VALUES(17,10771,10269,3,0,1,1,42);
         INSERT INTO door_controls VALUES(17,10768,10267,3,500,0,0,0,8);",
    )?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    for member in scene.hub.members.values_mut() {
        member.position = [10768.5, 10267.5, 0.0];
    }
    let now = Instant::now();
    peer.refresh(now)?;
    let id = OnlineId(4);
    assert!(peer.tracks.get_mut(&id).unwrap().next(id, now)?.is_some());
    Ok((scene, peer))
}

/// Returns the requested mixed door state visible to the owner of `scene`.
///
/// # Errors
///
/// Propagates request, dispatch or transport failures.
///
/// # Panics
///
/// Requires exactly one combined ID 215 response with the other door unchanged.
fn snapshot(scene: &mut Scene) -> anyhow::Result<Vec<u8>> {
    let request = ChunkObjectStateRequest {
        chunks: vec![[1346, 1283]],
    }
    .encode()?;
    scene.hub.dispatch(OWNER, &request)?;
    let (jobs, _queue) = mpsc::channel(1);
    scene.hub.settle_windows(&jobs, 17);
    let mut replies = delivered(&mut scene.viewer)?;
    assert_eq!(replies.len(), 1);
    let state = replies.pop().unwrap();
    assert_eq!(&state[..9], &[0x86, 0, 215, 5, 66, 5, 3, 0, 24]);
    assert_eq!(
        &state[24..],
        &[
            0, 43, 0, 3, 0, 0x20, 0x97, 0xce, 0, 7, 0, 1, 1, 0, 0, 0, 42, 255, 255
        ]
    );
    Ok(state)
}

/// Reads the stored opening and the corresponding revision in `scene`.
///
/// # Errors
///
/// Propagates SQL errors and missing test records.
fn saved(scene: &Scene) -> rusqlite::Result<(bool, i64)> {
    scene.db.query_row(
        "SELECT open,revision FROM door_states JOIN door_controls USING(reset_id,x,y)
         WHERE reset_id=17 AND x=10768 AND y=10267",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

/// Verifies both report orders, no early publication, subsequent closure and reload.
///
/// # Errors
///
/// Propagates setup, dispatch, delivery and transaction errors.
///
/// # Panics
///
/// Fails if any report duplicates a logical action, echoes to its sender or loses another lock.
#[test]
fn door_commit_updates_observers_and_merged_snapshot() -> anyhow::Result<()> {
    for pair in [[OPEN, CLOSED], [CLOSED, OPEN]] {
        let (mut scene, mut peer) = setup()?;
        let (jobs, mut queue) = mpsc::channel(1);
        assert!(scene.hub.dispatch(OWNER, OPEN).is_err());
        let initial = snapshot(&mut scene)?;
        assert_eq!(initial[17], 0);
        for body in pair.into_iter().chain([OPEN]) {
            scene.hub.dispatch(OWNER, body)?;
        }
        scene.hub.settle_windows(&jobs, 17);
        let Work::Door(job) = queue.try_recv()? else {
            panic!("missing door job")
        };
        assert_eq!(saved(&scene)?, (false, 8));
        assert!(delivered(&mut peer)?.is_empty());
        job.run(&mut scene.db);
        assert_eq!(saved(&scene)?, (true, 9));
        TIMELINE.with_borrow(|v| assert!(v.is_empty()));
        scene.hub.settle_windows(&jobs, 17);
        assert_eq!(delivered(&mut peer)?, [OPEN]);
        assert!(delivered(&mut scene.viewer)?.is_empty());
        let mut opened = initial.clone();
        opened[17] = 1;
        assert_eq!(snapshot(&mut scene)?, opened);
        scene.hub.dispatch(OWNER, OPEN)?;
        scene.hub.settle_windows(&jobs, 17);
        assert!(queue.is_empty());
        std::thread::sleep(Duration::from_millis(255));
        // Closing from across the north edge is also in range.
        scene.hub.members.get_mut(&OWNER).unwrap().position[1] -= 1.0;
        scene.hub.dispatch(OWNER, CLOSED)?;
        scene.hub.settle_windows(&jobs, 17);
        let Work::Door(job) = queue.try_recv()? else {
            panic!("missing close")
        };
        job.run(&mut scene.db);
        scene.hub.settle_windows(&jobs, 17);
        assert_eq!(saved(&scene)?, (false, 10));
        assert_eq!(delivered(&mut peer)?, [CLOSED]);
        scene.hub.windows = Changes::load(&scene.db, 17)?;
        assert_eq!(snapshot(&mut scene)?, initial);
        TIMELINE.with_borrow(|v| {
            assert!(matches!(
                v.as_slice(),
                [
                    Notice::Applied(Event {
                        session: OWNER,
                        action: Action::Door { open: true, .. }
                    }),
                    Notice::Applied(Event {
                        session: OWNER,
                        action: Action::Door { open: false, .. }
                    })
                ]
            ))
        });
    }
    Ok(())
}

/// Rejects forged state, stale controls and unauthorized access before any decision.
///
/// # Errors
///
/// Propagates setup, request and transport errors.
///
/// # Panics
///
/// Fails if reports can alter locks, health or identity, or target a door at range.
#[test]
fn door_reports_require_exact_control_and_actor() -> anyhow::Result<()> {
    let (mut scene, mut peer) = setup()?;
    snapshot(&mut scene)?;
    for (offset, byte) in [
        (15, 2),
        (20, 1),
        (21, 1),
        (22, 1),
        (23, 1),
        (27, 0),
        (29, 8),
    ] {
        let mut forged = OPEN.to_vec();
        forged[offset] = byte;
        assert!(scene.hub.dispatch(OWNER, &forged).is_err());
    }
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] += 1.0;
    assert!(scene.hub.dispatch(OWNER, OPEN).is_err());
    let (jobs, queue) = mpsc::channel(1);
    scene.hub.settle_windows(&jobs, 17);
    assert!(queue.is_empty() && delivered(&mut peer)?.is_empty());
    assert_eq!(saved(&scene)?, (false, 8));
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    Ok(())
}

/// Tests loader validation even when an older table permits malformed values.
///
/// # Errors
///
/// Propagates setup and corruption injection failures.
///
/// # Panics
///
/// Fails if an invalid record, a locked door or a different reset grants control.
#[test]
fn door_control_loader_rechecks_all_columns() -> anyhow::Result<()> {
    let (scene, _) = setup()?;
    scene
        .db
        .execute_batch("PRAGMA ignore_check_constraints=ON")?;
    for fields in [
        "x=10767",
        "object_index=2",
        "x=10771,y=10269",
        "health=499",
        "barricaded=1",
        "obstructed=1",
        "custom_lock=1",
        "revision=-1",
    ] {
        scene
            .db
            .execute(&format!("UPDATE door_controls SET {fields}"), [])?;
        assert!(Changes::load(&scene.db, 17).is_err(), "{fields}");
        assert!(!Changes::load(&scene.db, 18)?.has_snapshots());
        scene.db.execute(
            "UPDATE door_controls SET x=10768,y=10267,object_index=3,health=500,
            barricaded=0,obstructed=0,custom_lock=0,revision=8",
            [],
        )?;
    }
    Ok(())
}

/// Checks veto, intervening movement, departure and compare-and-set rollback.
///
/// # Errors
///
/// Propagates setup, policy, transaction and delivery errors.
///
/// # Panics
///
/// Fails on double observation, broadcast of failed changes or a partial database write.
#[test]
fn door_rejection_is_private_and_atomic() -> anyhow::Result<()> {
    for failure in ["veto", "move", "leave", "revision", "reset"] {
        let (mut scene, mut peer) = setup()?;
        snapshot(&mut scene)?;
        if failure == "veto" {
            Arc::get_mut(&mut scene.hub.events)
                .unwrap()
                .before(1, |event, edit| {
                    assert!(matches!(event.action, Action::Door { open: true, .. }));
                    assert!(matches!(edit, Edit::None));
                    Decision::Cancel
                });
        }
        let (jobs, mut queue) = mpsc::channel(1);
        scene.hub.dispatch(OWNER, OPEN)?;
        match failure {
            "veto" => assert!(scene.hub.dispatch(OWNER, OPEN).is_err()),
            "move" => scene.hub.members.get_mut(&OWNER).unwrap().position[0] += 1.0,
            "leave" => scene.hub.leave(OWNER),
            "revision" => {
                scene
                    .db
                    .execute("UPDATE door_controls SET revision=9", [])?;
            }
            "reset" => {
                scene.db.execute("UPDATE world_state SET seed=18", [])?;
            }
            _ => unreachable!(),
        }
        scene.hub.settle_windows(&jobs, 17);
        if matches!(failure, "revision" | "reset") {
            let Work::Door(job) = queue.try_recv()? else {
                panic!("missing door job")
            };
            job.run(&mut scene.db);
            scene.hub.settle_windows(&jobs, 17);
        }
        assert!(queue.is_empty() && delivered(&mut peer)?.is_empty());
        assert_eq!(
            saved(&scene)?,
            (false, if failure == "revision" { 9 } else { 8 })
        );
        TIMELINE.with_borrow(|v| match failure {
            "veto" => assert!(matches!(v.as_slice(), [Notice::Cancelled(_)])),
            "leave" => assert!(matches!(
                v.as_slice(),
                [Notice::Cancelled(_), Notice::Left(OWNER)]
            )),
            _ => assert!(matches!(v.as_slice(), [Notice::Rejected(_)])),
        });
    }
    Ok(())
}

/// Proves that an accepted write outlives its session without reusing the actor ID.
///
/// # Errors
///
/// Propagates setup, dispatch, transaction and observer delivery failures.
///
/// # Panics
///
/// Fails if a departed player's generation is published or the door is not saved.
#[test]
fn door_commit_after_departure_uses_state_only() -> anyhow::Result<()> {
    let (mut scene, mut peer) = setup()?;
    let mut expected = snapshot(&mut scene)?;
    expected[17] = 1;
    let (jobs, mut queue) = mpsc::channel(1);
    scene.hub.dispatch(OWNER, OPEN)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Door(job) = queue.try_recv()? else {
        panic!("missing door job")
    };
    scene.hub.leave(OWNER);
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut peer)?, [expected]);
    assert_eq!(saved(&scene)?, (true, 9));
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [Notice::Left(OWNER), Notice::Applied(_)]
        ))
    });
    Ok(())
}

/// A first indoor opening needs no manually seeded door or lock record.
///
/// # Errors
///
/// Propagates an unexpected routing, worker, reload or delivery error.
///
/// # Panics
///
/// Fails on duplicate work or a lost anonymous state replay.
#[test]
fn first_indoor_door_survives_reload() -> anyhow::Result<()> {
    let (mut scene, _peer) = room()?;
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10768.5, 10267.5, 0.];
    let (jobs, mut queue) = mpsc::channel(1);
    scene.hub.dispatch(OWNER, OPEN)?;
    scene.hub.dispatch(OWNER, OPEN)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Door(job) = queue.try_recv()? else {
        panic!("expected a door commit")
    };
    assert!(queue.is_empty());
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(TIMELINE.with_borrow(Vec::len), 1);
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    let mut replay = OPEN.to_vec();
    replay[28..30].copy_from_slice(&(-1_i16).to_be_bytes());
    let request = ChunkObjectStateRequest {
        chunks: vec![[1346, 1283]],
    }
    .encode()?;
    scene.hub.dispatch(OWNER, &request)?;
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut scene.viewer)?, [replay]);
    Ok(())
}

/// Verifies transitions and anonymous chunk replay in a basement and on upper floors.
///
/// # Errors
///
/// Propagates fixture, transaction, routing and transport errors.
///
/// # Panics
///
/// Fails if a different floor can act or the exact index is not restored.
#[test]
fn signed_door_addresses() -> anyhow::Result<()> {
    for (x, y, z, index, transition) in [
        (435_u16, 9837_u16, -1_i8, 3, OPEN),
        (45, 9430, 1, 5, OPEN),
        (748, 9852, 2, 4, OPEN),
        (12768, 1531, 27, 3, OPEN),
        (6928, 8088, 0, 3, CLOSED),
    ] {
        let (mut scene, _peer) = room()?;
        let (jobs, mut queue) = mpsc::channel(1);
        let mut report = transition.to_vec();
        report[3..7].copy_from_slice(&i32::from(x).to_be_bytes());
        report[7..11].copy_from_slice(&i32::from(y).to_be_bytes());
        report[11..15].copy_from_slice(&i32::from(z).to_be_bytes());
        report[15] = index;
        let mut position = [f32::from(x) + 0.5, f32::from(y) + 0.5, f32::from(z) + 1.0];
        scene.hub.members.get_mut(&OWNER).unwrap().position = position;
        assert!(scene.hub.dispatch(OWNER, &report).is_err());
        scene.hub.settle_windows(&jobs, 17);
        assert!(queue.is_empty());
        position[2] = f32::from(z);
        scene.hub.members.get_mut(&OWNER).unwrap().position = position;
        scene.hub.dispatch(OWNER, &report)?;
        scene.hub.settle_windows(&jobs, 17);
        let Work::Door(job) = queue.try_recv()? else {
            panic!("missing indexed commitment")
        };
        job.run(&mut scene.db);
        scene.hub.settle_windows(&jobs, 17);
        scene.hub.windows = Changes::load(&scene.db, 17)?;
        report[28..30].copy_from_slice(&(-1_i16).to_be_bytes());
        let request = ChunkObjectStateRequest {
            chunks: vec![[i16::try_from(x / 8)?, i16::try_from(y / 8)?]],
        }
        .encode()?;
        scene.hub.dispatch(OWNER, &request)?;
        scene.hub.settle_windows(&jobs, 17);
        assert_eq!(delivered(&mut scene.viewer)?, [report]);
    }
    Ok(())
}

/// Rejects the first exterior opening even with a correct observer and door ID.
///
/// # Errors
///
/// Propagates fixture and channel failures.
///
/// # Panics
///
/// Fails on any accepted report, storage request or event from the exterior.
#[test]
fn exterior_cannot_establish_unlocked_state() -> anyhow::Result<()> {
    let (mut scene, _peer) = room()?;
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10768.5, 10266.5, 0.];
    let (jobs, queue) = mpsc::channel(1);
    assert!(scene.hub.dispatch(OWNER, OPEN).is_err());
    scene.hub.settle_windows(&jobs, 17);
    assert!(queue.is_empty() && TIMELINE.with_borrow(Vec::is_empty));
    Ok(())
}

/// An anonymous commit cannot disappear behind an in-progress chunk replay.
///
/// # Errors
///
/// Propagates fixture, request, worker or transport failures.
///
/// # Panics
///
/// Fails if the last packet exposes a departed actor or a stale door state.
#[test]
fn door_change_during_chunk_replay() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    for (x, y, index) in [
        (400, 9650, 5),
        (402, 9650, 3),
        (400, 9652, 4),
        (402, 9652, 5),
        (402, 9653, 4),
    ] {
        scene.db.execute(
            "INSERT INTO map_door_changes VALUES(17,?1,?2,0,?3,0,1)",
            rusqlite::params![x, y, index],
        )?;
    }
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    for member in scene.hub.members.values_mut() {
        member.position = [400.5, 9650.5, 0.];
    }
    let mut report = OPEN.to_vec();
    report[3..7].copy_from_slice(&400_i32.to_be_bytes());
    report[7..11].copy_from_slice(&9650_i32.to_be_bytes());
    report[15] = 5;
    let (jobs, mut queue) = mpsc::channel(1);
    let request = ChunkObjectStateRequest {
        chunks: vec![[50, 1206]],
    }
    .encode()?;
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.dispatch(OWNER, &report)?;
    scene.hub.settle_windows(&jobs, 17);
    let first = delivered(&mut peer)?;
    assert_eq!(first.len(), 4);
    assert!(first.iter().all(|body| body[17] == 0));
    let Work::Door(job) = queue.try_recv()? else {
        panic!("missing door job")
    };
    scene.hub.leave(OWNER);
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    report[28..30].copy_from_slice(&(-1_i16).to_be_bytes());
    let last = delivered(&mut peer)?;
    assert_eq!(last.len(), 2);
    assert!(last.contains(&report));
    scene.hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut peer)?.is_empty());
    Ok(())
}
