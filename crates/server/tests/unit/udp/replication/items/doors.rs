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
    use world::geometry::{collision::NORTH, terrain::tile};
    let host = [10768, 10267, 0];
    let terrain = tile(host).unwrap();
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
        assert_eq!(scene.hub.windows.barriers(host, terrain).walk, NORTH);
        TIMELINE.with_borrow(|v| assert!(v.is_empty()));
        scene.hub.settle_windows(&jobs, 17);
        assert_eq!(scene.hub.windows.barriers(host, terrain).walk, 0);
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
        assert_eq!(scene.hub.windows.barriers(host, terrain).walk, NORTH);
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

/// Captured opening through a middle member of a four-section garage.
const GARAGE_OPEN: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../protocol/tests/fixtures/services/197-garage-open.bin"
));
/// Captured closure through the first end of the same assembly.
const GARAGE_CLOSED: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../protocol/tests/fixtures/services/197-garage-closed.bin"
));

/// Exercises both selected roots, actor delivery and durable group identity.
///
/// # Errors
///
/// Propagates setup, routing, transaction and replay failures.
///
/// # Panics
///
/// Fails on a duplicate action, a partial change or an incorrect replay.
#[test]
fn garage_members_share_one_revision() -> anyhow::Result<()> {
    use protocol::objects::GarageReport;
    let (mut scene, mut peer) = setup()?;
    let (jobs, mut queue) = mpsc::channel(1);
    for (revision, body, position) in [
        (1_i64, GARAGE_OPEN, [10768.5, 10262.5, 0.]),
        (2, GARAGE_CLOSED, [10769.5, 10263.5, 0.]),
    ] {
        scene.hub.members.get_mut(&OWNER).unwrap().position = position;
        scene.hub.dispatch(OWNER, body)?;
        scene.hub.dispatch(OWNER, body)?;
        scene.hub.settle_windows(&jobs, 17);
        let Work::Door(job) = queue.try_recv()? else {
            panic!("missing garage job")
        };
        assert!(queue.is_empty() && delivered(&mut peer)?.is_empty());
        job.run(&mut scene.db);
        scene.hub.settle_windows(&jobs, 17);
        assert_eq!(delivered(&mut peer)?, [body]);
        let saved: (i32, i32, bool, i64, i64) = scene.db.query_row(
            "SELECT x,y,open,revision,count(*) FROM map_group_changes WHERE reset_id=17",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
        assert_eq!(saved, (10769, 10263, revision == 1, revision, 1));
        scene.hub.windows = Changes::load(&scene.db, 17)?;
        let request = ChunkObjectStateRequest {
            chunks: vec![[1346, 1282]],
        }
        .encode()?;
        scene.hub.dispatch(OWNER, &request)?;
        scene.hub.settle_windows(&jobs, 17);
        let replies = delivered(&mut scene.viewer)?;
        assert_eq!(replies.len(), 1);
        let replay = GarageReport::decode(&replies[0])?;
        assert_eq!(replay.door.open, revision == 1);
        assert_eq!(replay.door.player, None);
        assert_eq!(replay.parts, GarageReport::decode(GARAGE_CLOSED)?.parts);
    }
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [Notice::Applied(_), Notice::Applied(_)]
        ))
    });
    Ok(())
}

/// Rejects forged members and a valid garage from the locked side.
///
/// # Errors
///
/// Propagates scene creation, codec and transport errors.
///
/// # Panics
///
/// Fails if an invalid member, ordinal, side or stale actor authorizes a write.
#[test]
fn garage_members_and_actor_are_rechecked() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let (jobs, queue) = mpsc::channel(1);
    let place = |scene: &mut Scene, x| {
        scene.hub.members.get_mut(&OWNER).unwrap().position = [x, 10262.5, 0.]
    };
    place(&mut scene, 10769.5);
    assert!(scene.hub.dispatch(OWNER, GARAGE_OPEN).is_err());
    place(&mut scene, 10768.5);
    let mut missing = GARAGE_OPEN[..68].to_vec();
    missing[31] = 3;
    let mut forged = GARAGE_OPEN.to_vec();
    forged[46] = 2;
    let mut single = GARAGE_OPEN[..31].to_vec();
    single[30] = 0;
    for body in [missing, forged, single] {
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
    }
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    scene.hub.dispatch(OWNER, GARAGE_OPEN)?;
    place(&mut scene, 10767.5);
    scene.hub.settle_windows(&jobs, 17);
    assert!(queue.is_empty() && delivered(&mut peer)?.is_empty());
    TIMELINE.with_borrow(|v| assert!(matches!(v.as_slice(), [Notice::Rejected(_)])));
    Ok(())
}

/// A cross-chunk group replays through a local section in each chunk.
///
/// # Errors
///
/// Propagates setup, storage, codec and delivery failures.
///
/// # Panics
///
/// Fails on a lost member, wrong local root or duplicate replay within a chunk.
#[test]
fn north_garage_spans_chunks() -> anyhow::Result<()> {
    use protocol::objects::GarageReport;
    let (mut scene, _peer) = room()?;
    scene.db.execute(
        "INSERT INTO map_group_changes VALUES(17,415,9691,0,2,1,1)",
        [],
    )?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.members.get_mut(&OWNER).unwrap().position = [415.5, 9691.5, 0.];
    let (jobs, _queue) = mpsc::channel(1);
    let request = ChunkObjectStateRequest {
        chunks: vec![[51, 1211], [52, 1211]],
    }
    .encode()?;
    scene.hub.dispatch(OWNER, &request)?;
    scene.hub.settle_windows(&jobs, 17);
    let replies = delivered(&mut scene.viewer)?;
    assert_eq!(replies.len(), 2);
    for (body, (x, index)) in replies.iter().zip([(415, 2), (416, 1)]) {
        let state = GarageReport::decode(body)?;
        assert_eq!(
            (state.door.object.square.x, state.door.object.index),
            (x, index)
        );
        assert_eq!(state.parts.len(), 4);
        assert!(state.door.open && state.door.player.is_none());
    }
    scene
        .db
        .execute("UPDATE map_group_changes SET x=416,object_index=1", [])?;
    assert!(Changes::load(&scene.db, 17).is_err());
    Ok(())
}

/// Builds the common 31-byte report for a verified test `square` and `index`.
///
/// The caller chooses `open` and full `health` for the installed material.
///
/// # Errors
///
/// Propagates unsupported fixture fields.
fn leaf(square: [i32; 3], index: i16, open: bool, health: i32) -> anyhow::Result<Vec<u8>> {
    use protocol::objects::{DoorReport, Object, Square};
    let [x, y, z] = square;
    let object = Object {
        square: Square {
            x,
            y,
            z: z.try_into()?,
        },
        index,
    };
    Ok(DoorReport::leaf_state(
        object,
        open,
        health,
        Some(OnlineId(4)),
    )?)
}

/// Checks supplemental map leaves, material bounds, both sides of climbable
/// gates and the retained room-side policy on ordinary doors.
///
/// # Errors
///
/// Propagates fixture, transaction, state restoration and transport errors.
///
/// # Panics
///
/// Fails on forged health, missing controls or an invented first unlock.
#[test]
fn gate_and_non_diamond_floor() -> anyhow::Result<()> {
    for (tile, index, health, position) in [
        ([34, 9436, 0], 1, 100, [33.5, 9436.5, 0.]),
        ([34, 9436, 0], 1, 100, [34.5, 9436.5, 0.]),
        ([47, 9427, 1], 3, 500, [47.5, 9427.5, 1.]),
    ] {
        let (mut scene, _peer) = room()?;
        let (jobs, mut queue) = mpsc::channel(1);
        let actor = scene.hub.members.get_mut(&OWNER).unwrap();
        actor.position = position;
        let forged = leaf(tile, index, true, 600 - health)?;
        assert!(scene.hub.dispatch(OWNER, &forged).is_err());
        let body = leaf(tile, index, true, health)?;
        scene.hub.dispatch(OWNER, &body)?;
        scene.hub.settle_windows(&jobs, 17);
        let Work::Door(job) = queue.try_recv()? else {
            panic!("missing gate write")
        };
        job.run(&mut scene.db);
        scene.hub.settle_windows(&jobs, 17);
        scene.hub.windows = Changes::load(&scene.db, 17)?;
        let request = ChunkObjectStateRequest {
            chunks: vec![[i16::try_from(tile[0] / 8)?, i16::try_from(tile[1] / 8)?]],
        }
        .encode()?;
        scene.hub.dispatch(OWNER, &request)?;
        scene.hub.settle_windows(&jobs, 17);
        let mut expected = body;
        expected[28..30].copy_from_slice(&(-1_i16).to_be_bytes());
        assert_eq!(delivered(&mut scene.viewer)?, [expected]);
        TIMELINE.with_borrow(|v| assert!(matches!(v.as_slice(), [Notice::Applied(_)])));
    }
    Ok(())
}

/// Verifies moving inner members, the stationary reporting end and reload.
///
/// # Errors
///
/// Propagates setup, routing, codec and persistence errors.
///
/// # Panics
///
/// Fails if a report through a moved member creates a second state or if
/// an actor far from the new footprint can operate the open door.
#[test]
fn double_door_uses_current_footprint() -> anyhow::Result<()> {
    let (mut scene, _peer) = room()?;
    let (jobs, mut queue) = mpsc::channel(1);
    let anchor = [729, 12145, 0];
    let place =
        |scene: &mut Scene, x, y| scene.hub.members.get_mut(&OWNER).unwrap().position = [x, y, 0.];
    place(&mut scene, 730.5, 12145.5);
    assert!(
        scene
            .hub
            .dispatch(OWNER, &leaf([730, 12145, 0], 1, true, 100)?)
            .is_err()
    );
    for open in [true, false] {
        let body = leaf(anchor, 1, open, 100)?;
        if !open {
            assert!(scene.hub.dispatch(OWNER, &body).is_err());
            place(&mut scene, 729.5, 12146.5);
        }
        scene.hub.dispatch(OWNER, &body)?;
        scene.hub.dispatch(OWNER, &body)?;
        scene.hub.settle_windows(&jobs, 17);
        let Work::Door(job) = queue.try_recv()? else {
            panic!("missing double-door write")
        };
        assert!(queue.is_empty());
        job.run(&mut scene.db);
        scene.hub.settle_windows(&jobs, 17);
        scene.hub.windows = Changes::load(&scene.db, 17)?;
    }
    let saved: (bool, i64, i64) = scene.db.query_row(
        "SELECT open,revision,count(*) FROM map_group_changes",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    assert_eq!(saved, (false, 2, 1));
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [Notice::Applied(_), Notice::Applied(_)]
        ))
    });
    Ok(())
}

/// A group straddling four chunks waits for a complete view, then replays once.
///
/// # Errors
///
/// Propagates fixture, request, storage and transport errors.
///
/// # Panics
///
/// Fails if the outer post is sent alone or the final chunk loses the update.
#[test]
fn double_door_waits_for_complete_view() -> anyhow::Result<()> {
    let (mut scene, _peer) = room()?;
    scene.db.execute(
        "INSERT INTO map_group_changes VALUES(17,534,9903,0,1,1,1)",
        [],
    )?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    let (jobs, _queue) = mpsc::channel(1);
    let actor = scene.hub.members.get_mut(&OWNER).unwrap();
    actor.width = 3;
    actor.position = [525.5, 9893.5, 0.];
    scene.hub.windows.schedule(OWNER, [66, 1237]);
    scene.hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut scene.viewer)?.is_empty());
    scene.hub.members.get_mut(&OWNER).unwrap().position = [534.5, 9903.5, 0.];
    for key in [[66, 1238], [67, 1237], [67, 1238]] {
        scene.hub.windows.schedule(OWNER, key);
    }
    scene.hub.settle_windows(&jobs, 17);
    let mut expected = leaf([534, 9903, 0], 1, true, 100)?;
    expected[28..30].copy_from_slice(&(-1_i16).to_be_bytes());
    assert_eq!(delivered(&mut scene.viewer)?, [expected]);
    Ok(())
}

/// A policy veto and a lost revision each preserve the entire assembly.
///
/// # Errors
///
/// Propagates fixture setup, dispatch, delivery and database errors.
///
/// # Panics
///
/// Fails on a partial transition or duplicate decision after a retry.
#[test]
fn garage_veto_and_stale_owner_are_atomic() -> anyhow::Result<()> {
    for cancel in [true, false] {
        let (mut scene, mut peer) = room()?;
        scene.hub.members.get_mut(&OWNER).unwrap().position = [10768.5, 10262.5, 0.];
        if cancel {
            Arc::get_mut(&mut scene.hub.events)
                .unwrap()
                .before(1, |event, edit| {
                    assert!(matches!(event.action, Action::Door { open: true, .. }));
                    assert!(matches!(edit, Edit::None));
                    Decision::Cancel
                });
        }
        let (jobs, mut queue) = mpsc::channel(1);
        scene.hub.dispatch(OWNER, GARAGE_OPEN)?;
        scene.hub.dispatch(OWNER, GARAGE_OPEN)?;
        scene.hub.settle_windows(&jobs, 17);
        if !cancel {
            let Work::Door(job) = queue.try_recv()? else {
                panic!("missing group job")
            };
            scene.db.execute(
                "INSERT INTO map_group_changes VALUES(17,10769,10263,0,1,0,2)",
                [],
            )?;
            job.run(&mut scene.db);
            scene.hub.settle_windows(&jobs, 17);
        }
        assert!(queue.is_empty() && delivered(&mut peer)?.is_empty());
        let changed: i64 = scene.db.query_row(
            "SELECT count(*) FROM map_group_changes WHERE open<>0",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(changed, 0);
        TIMELINE.with_borrow(|v| match (cancel, v.as_slice()) {
            (true, [Notice::Cancelled(_)]) | (false, [Notice::Rejected(_)]) => (),
            _ => panic!("incorrect decision count or outcome"),
        });
    }
    Ok(())
}
