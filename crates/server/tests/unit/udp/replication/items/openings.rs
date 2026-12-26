//! Household window and curtain actions with the confirmed reply order.

use super::*;

/// Borrows one verified household message by fixture stem.
macro_rules! observed {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../protocol/tests/fixtures/terrain-observed/",
            $name,
            ".bin"
        ))
        .as_slice()
    };
}

/// Rebinds the existing client fixture to the household reference and target.
///
/// # Panics
///
/// Requires the captured NetObject to end the request body.
fn request(curtain: bool) -> Vec<u8> {
    let mut body = if curtain {
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/curtain-toggle.bin")
            .to_vec()
    } else {
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/window-toggle.bin")
            .to_vec()
    };
    body[3] = if curtain { 140 } else { 132 };
    let xy = body.len() - 9;
    body[xy..xy + 4].copy_from_slice(&10720_i32.to_be_bytes());
    body[xy + 4..xy + 8].copy_from_slice(&10630_i32.to_be_bytes());
    body
}

/// Rebinds the captured pane request and report to a ground-floor `host`.
///
/// # Panics
///
/// Requires the verified request and report fields at their stock offsets.
fn new_pane([x, y]: [i32; 2]) -> (Vec<u8>, Vec<u8>) {
    let mut action = request(false);
    action[59..61].copy_from_slice(&2_i16.to_be_bytes());
    action[61..65].copy_from_slice(&x.to_be_bytes());
    action[65..69].copy_from_slice(&y.to_be_bytes());
    let mut report = observed!("pane-open").to_vec();
    report[3..7].copy_from_slice(&x.to_be_bytes());
    report[7..11].copy_from_slice(&y.to_be_bytes());
    report[15] = 2;
    (action, report)
}

/// Opens a verified pane from inside with no pre-existing control row.
///
/// # Errors
///
/// Propagates fixture, dispatch, delivery and SQLite errors.
///
/// # Panics
///
/// Fails on a missing animation grant, premature insertion or lost durable opening.
#[test]
fn first_indoor_window_opening() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let (action, report) = new_pane([10774, 10270]);
    for member in scene.hub.members.values_mut() {
        member.position = [10773.5, 10270.5, 0.0];
    }
    let mut wire = transport()?;
    let (jobs, mut queue) = mpsc::channel(1);
    assert!(scene.hub.dispatch(OWNER, &report).is_err());
    scene.hub.dispatch(OWNER, &action)?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, observed!("pane-accept").to_vec())]
    );
    std::thread::sleep(Duration::from_millis(25));
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, observed!("pane-done").to_vec())]
    );
    assert!(queue.is_empty());
    scene.hub.dispatch(OWNER, &report)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Opening(job) = queue.try_recv()? else {
        panic!("missing first-opening job")
    };
    assert_eq!(
        scene
            .db
            .query_row("SELECT COUNT(*) FROM window_controls", [], |row| row
                .get::<_, i64>(0))?,
        0
    );
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut peer)?, [report]);
    assert!(delivered(&mut scene.viewer)?.is_empty());
    let position: (bool, i64) = scene.db.query_row(
        "SELECT open, revision FROM window_controls WHERE reset_id=17 AND x=10774 AND y=10270 AND object_index=2 AND locked=0 AND health=50",
        [], |row| Ok((row.get(0)?, row.get(1)?)))?;
    assert_eq!(position, (true, 1));
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    assert!(scene.hub.windows.has_snapshots());
    Ok(())
}

/// Rejects exterior access, a blocked room side, movement and owner cancellation.
///
/// # Errors
///
/// Propagates fixture, request and database errors.
///
/// # Panics
///
/// Fails on an unauthorized reservation, an early write or a stale report.
#[test]
fn first_window_requires_a_clear_indoor_side_until_confirmation() -> anyhow::Result<()> {
    let (mut scene, _) = room()?;
    let (action, report) = new_pane([10774, 10270]);
    let (jobs, queue) = mpsc::channel(1);
    for location in [
        [10774.5, 10270.5, 0.0],
        [10773.5, 10269.5, 0.0],
        [10773.5, 10270.5, 1.0],
    ] {
        scene.hub.members.get_mut(&OWNER).unwrap().position = location;
        assert!(scene.hub.dispatch(OWNER, &action).is_err());
    }
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10772.5, 10267.5, 0.0];
    assert!(
        scene
            .hub
            .dispatch(OWNER, &new_pane([10772, 10267]).0)
            .is_err()
    );
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10773.5, 10270.5, 0.0];
    scene.hub.dispatch(OWNER, &action)?;
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] += 1.0;
    scene.hub.settle_windows(&jobs, 17);
    assert!(!scene.hub.windows.timed(OWNER));
    assert!(scene.hub.dispatch(OWNER, &report).is_err());
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] -= 1.0;
    let mut again = action;
    again[3] += 1;
    scene.hub.dispatch(OWNER, &again)?;
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(again[3])).encode()?)?;
    assert!(!scene.hub.windows.timed(OWNER));
    assert!(queue.is_empty());
    assert_eq!(
        scene
            .db
            .query_row("SELECT COUNT(*) FROM window_controls", [], |row| row
                .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

/// Checks a race against another writer after success on the client.
///
/// # Errors
///
/// Propagates fixture, SQLite and dispatch errors.
///
/// # Panics
///
/// Fails if insertion overwrites a competing row, publishes to a witness
/// or issues a speculative lock repair to the first actor.
#[test]
fn first_opening_cannot_override_a_concurrent_control() -> anyhow::Result<()> {
    let (mut scene, mut witness) = room()?;
    let (action, report) = new_pane([10767, 10277]);
    for member in scene.hub.members.values_mut() {
        member.position = [10767.5, 10276.5, 0.0];
    }
    let (jobs, mut pending) = mpsc::channel(1);
    scene.hub.dispatch(OWNER, &action)?;
    std::thread::sleep(Duration::from_millis(25));
    scene.hub.settle_windows(&jobs, 17);
    scene.hub.dispatch(OWNER, &report)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Opening(job) = pending.try_recv()? else {
        panic!("missing first-opening job")
    };
    scene.db.execute(
        "INSERT INTO window_controls VALUES(17,10767,10277,2,0,50,0,0,0,0,NULL,0,0,7)",
        [],
    )?;
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert!(scene.hub.members[&OWNER].changes.is_none());
    assert!(delivered(&mut witness)?.is_empty());
    assert_eq!(
        scene
            .db
            .query_row("SELECT open,revision FROM window_controls", [], |row| Ok((
                row.get::<_, bool>(0)?,
                row.get::<_, i64>(1)?
            )))?,
        (false, 7)
    );
    assert!(Changes::load(&scene.db, 17)?.has_snapshots());
    Ok(())
}

/// Preserves a permanent shop lock while admitting a timed strike on the same pane.
///
/// # Errors
///
/// Propagates fixture, dispatch, projection and SQLite failures.
///
/// # Panics
///
/// Fails if either observed target opens improperly, resolves to the wrong
/// landing, changes a legacy impact row or fails to restore after a restart.
#[test]
fn facade_impacts_commit_without_replacing_legacy_indices() -> anyhow::Result<()> {
    for (body, position, shop) in [
        (
            include_bytes!("../../../../../../protocol/tests/fixtures/equipment/shop-smash.bin")
                .as_slice(),
            [11686.5, 8375.5, 0.0],
            true,
        ),
        (
            include_bytes!("../../../../../../protocol/tests/fixtures/equipment/office-smash.bin")
                .as_slice(),
            [11684.5, 8389.5, 0.0],
            false,
        ),
    ] {
        let (mut scene, mut witness) = room()?;
        for member in scene.hub.members.values_mut() {
            member.position = position;
        }
        if shop {
            let mut toggle = include_bytes!(
                "../../../../../../protocol/tests/fixtures/equipment/shop-toggle.bin"
            )
            .to_vec();
            toggle[45..47].copy_from_slice(&4_i16.to_be_bytes());
            assert!(scene.hub.dispatch(OWNER, &toggle).is_err());
        }
        let mut strike = body.to_vec();
        strike[41..43].copy_from_slice(&4_i16.to_be_bytes());
        scene.hub.dispatch(OWNER, &strike)?;
        assert!(scene.hub.windows.timed(OWNER));
        finish_strike(&mut scene)?;
        let [mut smash, mut glass] = pair();
        smash[4..14].copy_from_slice(&strike[55..65]);
        glass[3..11].copy_from_slice(&strike[57..65]);
        let expected = [smash, glass];
        assert_eq!(delivered(&mut witness)?, expected);
        assert_eq!(scene.live().health(), scene.saved()?.health());
        let counts: (i64, i64) = scene.db.query_row(
            "SELECT (SELECT count(*) FROM shopfront_impacts), (SELECT count(*) FROM window_impacts)", [],
            |r| Ok((r.get(0)?,r.get(1)?)))?;
        assert_eq!(counts, if shop { (1, 0) } else { (0, 1) });
        let mut fresh = Hub {
            windows: Changes::load(&scene.db, 17)?,
            ..Hub::default()
        };
        let (presence, mut late) =
            Presence::pair(OnlineId(12), "Late", 13, scene.live().appearance()?, 16);
        fresh.enter(SessionId(153), position, presence);
        let (jobs, _queue) = mpsc::channel(1);
        fresh.settle_windows(&jobs, 17);
        assert_eq!(delivered(&mut late)?, expected);
        if shop {
            scene
                .db
                .execute("UPDATE shopfront_impacts SET target_x=target_x+1", [])?;
            assert!(Changes::load(&scene.db, 17).is_err());
        }
    }
    Ok(())
}

/// Commits an initial indoor opening and replays its pane and attached curtain.
///
/// # Errors
///
/// Propagates fixture, request, worker, replay and storage errors.
///
/// # Panics
///
/// Fails if a curtain starts without an authorized pane or changes slot
/// after recovery. The address uses a wall-mounted unit before the pane.
#[test]
fn office_first_opening_restores_both_objects() -> anyhow::Result<()> {
    let (mut scene, mut witness) = room()?;
    for member in scene.hub.members.values_mut() {
        member.position = [11685.5, 8389.5, 0.0];
    }
    let (jobs, mut pending) = mpsc::channel(1);
    let (mut action, mut report) = new_pane([11685, 8389]);
    action[59..61].copy_from_slice(&3_i16.to_be_bytes());
    report[15] = 3;
    let mut toggle = request(true);
    let at = toggle.len() - 9;
    toggle[at..].copy_from_slice(&action[61..]);
    assert!(scene.hub.dispatch(OWNER, &toggle).is_err());
    scene.hub.dispatch(OWNER, &action)?;
    std::thread::sleep(Duration::from_millis(25));
    scene.hub.settle_windows(&jobs, 17);
    scene.hub.dispatch(OWNER, &report)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Opening(job) = pending.try_recv()? else {
        panic!("missing office opening")
    };
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(saved(&scene)?, (true, true, 1));
    assert_eq!(
        delivered(&mut witness)?.as_slice(),
        std::slice::from_ref(&report)
    );
    let refresh = ChunkObjectStateRequest {
        chunks: vec![[11685 / 8, 8389 / 8]],
    }
    .encode()?;
    let mut curtain = observed!("curtain-closed").to_vec();
    curtain[3..11].copy_from_slice(&report[3..11]);
    curtain[17] = 1;
    let expected = [report, curtain];
    for restored in [false, true] {
        if restored {
            scene.hub.windows = Changes::load(&scene.db, 17)?;
        }
        scene.hub.dispatch(PEER, &refresh)?;
        scene.hub.settle_windows(&jobs, 17);
        assert_eq!(delivered(&mut witness)?, expected);
    }
    Ok(())
}

/// A report on the wrong story cannot confirm an upstairs opening.
///
/// # Errors
///
/// Propagates fixture, request, worker, replay and transaction failures.
///
/// # Panics
///
/// Fails if the event accepts a floor mismatch, the controls are
/// persisted in a ground table or a restored view loses the floor.
#[test]
fn multilevel_opening_requires_exact_floor_and_signed_reply() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let (mut action, mut report) = new_pane([427, 9795]);
    action[69] = 1;
    for member in scene.hub.members.values_mut() {
        member.position = [427.5, 9795.5, 0.0];
    }
    assert!(scene.hub.dispatch(OWNER, &action).is_err());
    scene.hub.members.get_mut(&OWNER).unwrap().position[2] = 1.0;
    let (jobs, mut queue) = mpsc::channel(1);
    for open in [true, false] {
        scene.hub.dispatch(OWNER, &action)?;
        std::thread::sleep(Duration::from_millis(25));
        scene.hub.settle_windows(&jobs, 17);
        report[19] = u8::from(open);
        report[14] = 0;
        assert!(scene.hub.dispatch(OWNER, &report).is_err());
        report[14] = 1;
        scene.hub.dispatch(OWNER, &report)?;
        scene.hub.settle_windows(&jobs, 17);
        let Work::Opening(job) = queue.try_recv()? else {
            panic!("missing multilevel write")
        };
        job.run(&mut scene.db);
        scene.hub.settle_windows(&jobs, 17);
        assert_eq!(
            delivered(&mut peer)?.as_slice(),
            std::slice::from_ref(&report)
        );
        let state:(bool,i64,i64)=scene.db.query_row(
            "SELECT open,revision,(SELECT count(*) FROM window_controls) FROM level_window_controls WHERE reset_id=17 AND x=427 AND y=9795 AND z=1 AND object_index=2",[],
            |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        assert_eq!(state, (open, if open { 1 } else { 2 }, 0));
        scene.hub.windows = Changes::load(&scene.db, 17)?;
        action[3] += 1;
    }
    let mut strike = at_pane(427, 9795, 2);
    strike[3] = action[3];
    strike[65] = 1;
    scene.hub.dispatch(OWNER, &strike)?;
    finish_strike(&mut scene)?;
    let [mut smash, _] = pair();
    smash[4..14].copy_from_slice(&strike[55..65]);
    smash[14] = 1;
    assert_eq!(delivered(&mut peer)?, [smash]);
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    assert!(!scene.hub.windows.has_glass(Square {
        x: 426,
        y: 9795,
        z: 1
    }));
    assert!(!scene.hub.windows.has_glass(Square {
        x: 426,
        y: 9795,
        z: 0
    }));
    assert_eq!(
        scene.db.query_row(
            "SELECT health,revision FROM level_window_controls",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        )?,
        (0, 3)
    );
    Ok(())
}

/// Commits an opening from an interior basement room across a west edge.
///
/// # Errors
///
/// Propagates fixture, transaction and delivery failures.
///
/// # Panics
///
/// Fails on an unsigned confirmation, missing revision or wrong projection.
#[test]
fn multilevel_basement_opening_keeps_signed_confirmation() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    for member in scene.hub.members.values_mut() {
        member.position = [6672.5, 5247.5, -1.0];
    }
    let (mut action, mut report) = new_pane([6673, 5247]);
    action[69] = 255;
    let (jobs, mut queue) = mpsc::channel(1);
    scene.hub.dispatch(OWNER, &action)?;
    std::thread::sleep(Duration::from_millis(25));
    scene.hub.settle_windows(&jobs, 17);
    report[14] = 255;
    assert!(scene.hub.dispatch(OWNER, &report).is_err());
    report[11..15].copy_from_slice(&(-1_i32).to_be_bytes());
    scene.hub.dispatch(OWNER, &report)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Opening(job) = queue.try_recv()? else {
        panic!("missing basement opening")
    };
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut peer)?, [report]);
    let revision: i64 = scene.db.query_row(
        "SELECT revision FROM level_window_controls WHERE reset_id=17 AND x=6673 AND y=5247 AND z=-1 AND open=1",
        [], |row| row.get(0))?;
    assert_eq!(revision, 1);
    assert!(Changes::load(&scene.db, 17)?.has_snapshots());
    Ok(())
}

/// Commits a basement strike and verifies the exact glass elevation on reload.
///
/// # Errors
///
/// Propagates setup, routing, worker and durable read failures.
///
/// # Panics
///
/// Fails if a permanent pane opens, a negative level becomes zero or
/// the same tile on another floor gains glass.
#[test]
fn multilevel_basement_impact_keeps_negative_z() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    for member in scene.hub.members.values_mut() {
        member.position = [772.5, 9775.5, -1.0];
    }
    let (mut action, _) = new_pane([772, 9775]);
    action[60] = 1;
    action[69] = 255;
    assert!(scene.hub.dispatch(OWNER, &action).is_err());
    let mut strike = at_pane(772, 9775, 1);
    strike[65] = 255;
    scene.hub.dispatch(OWNER, &strike)?;
    finish_strike(&mut scene)?;
    let [mut smash, mut glass] = pair();
    smash[4..15].copy_from_slice(&strike[55..66]);
    glass[3..7].copy_from_slice(&772_i32.to_be_bytes());
    glass[7..11].copy_from_slice(&9774_i32.to_be_bytes());
    glass[11] = 255;
    assert_eq!(delivered(&mut peer)?, [smash, glass]);
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    let landing = Square {
        x: 772,
        y: 9774,
        z: -1,
    };
    assert!(scene.hub.windows.has_glass(landing));
    assert!(!scene.hub.windows.has_glass(Square { z: 0, ..landing }));
    scene
        .db
        .execute("UPDATE level_window_impacts SET target_y=target_y+1", [])?;
    assert!(Changes::load(&scene.db, 17).is_err());
    Ok(())
}

/// Restores a closed unlocked window and its open curtain in the active reset.
///
/// # Errors
///
/// Propagates fixture, database or admission errors.
fn setup() -> anyhow::Result<(Scene, Viewer)> {
    let (mut scene, peer) = room()?;
    scene.db.execute(
        "INSERT INTO window_controls VALUES(17,10720,10630,3,0,50,0,0,0,0,1,0,0,7)",
        [],
    )?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    for member in scene.hub.members.values_mut() {
        member.position = [10720.5, 10630.5, 0.0];
    }
    Ok((scene, peer))
}

/// Reads the stored pane, curtain and revision of `scene`.
///
/// # Errors
///
/// Propagates invalid or missing test rows.
fn saved(scene: &Scene) -> rusqlite::Result<(bool, bool, i64)> {
    scene.db.query_row(
        "SELECT open,curtain_open,revision FROM window_controls WHERE reset_id=17",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )
}

/// Tests the observed 20 ms grant, deferred transition and subsequent replay.
///
/// # Errors
///
/// Propagates setup, routing, worker and delivery errors.
///
/// # Panics
///
/// Fails on an unauthorized echo, early commit or repeated decision.
#[test]
fn opening_animation_precedes_claim_and_commit() -> anyhow::Result<()> {
    let (mut scene, mut peer) = setup()?;
    let (jobs, mut queue) = mpsc::channel(1);
    let mut wire = transport()?;
    let action = request(false);
    let report = observed!("pane-open");
    assert!(scene.hub.dispatch(OWNER, report).is_err());
    scene.hub.dispatch(OWNER, &action)?;
    assert!(scene.hub.dispatch(OWNER, &action).is_err());
    assert!(scene.hub.dispatch(OWNER, report).is_err());
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, observed!("pane-accept").to_vec())]
    );
    std::thread::sleep(Duration::from_millis(25));
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, observed!("pane-done").to_vec())]
    );
    assert!(queue.is_empty() && delivered(&mut peer)?.is_empty());
    assert!(scene.hub.dispatch(PEER, report).is_err());
    assert!(scene.hub.dispatch(OWNER, observed!("pane-closed")).is_err());
    scene.hub.dispatch(OWNER, report)?;
    assert!(scene.hub.dispatch(OWNER, report).is_err());
    scene.hub.settle_windows(&jobs, 17);
    let Work::Opening(job) = queue.try_recv()? else {
        panic!("missing window job")
    };
    assert_eq!(saved(&scene)?, (false, true, 7));
    job.run(&mut scene.db);
    assert!(delivered(&mut peer)?.is_empty());
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(saved(&scene)?, (true, true, 8));
    assert_eq!(delivered(&mut peer)?, [report]);
    assert!(delivered(&mut scene.viewer)?.is_empty());
    assert!(!scene.hub.windows.timed(OWNER));
    assert!(scene.hub.dispatch(OWNER, &action).is_err());
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    let refresh = ChunkObjectStateRequest {
        chunks: vec![[1340, 1328]],
    }
    .encode()?;
    scene.hub.dispatch(OWNER, &refresh)?;
    scene.hub.settle_windows(&jobs, 17);
    let replies = delivered(&mut scene.viewer)?;
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0], report);
    let mut curtain = observed!("curtain-closed").to_vec();
    curtain[17] = 1;
    assert_eq!(replies[1], curtain);
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [
                Notice::Started(
                    Event {
                        session: OWNER,
                        action: Action::WindowToggle { open: true, .. }
                    },
                    _
                ),
                Notice::Applied(Event {
                    session: OWNER,
                    action: Action::WindowToggle { open: true, .. }
                })
            ]
        ))
    });
    Ok(())
}

/// Confirms that server-side curtain completion waits for the durable write.
///
/// # Errors
///
/// Propagates request, delivery, storage and worker failures.
///
/// # Panics
///
/// Fails if the curtain changes early or any checked reply or delivery mode differs.
#[test]
fn curtain_commit_reaches_actor_and_observer() -> anyhow::Result<()> {
    let (mut scene, mut peer) = setup()?;
    let (jobs, mut queue) = mpsc::channel(1);
    let mut wire = transport()?;
    let action = request(true);
    scene.hub.dispatch(OWNER, &action)?;
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, observed!("curtain-accept").to_vec())]
    );
    let Work::Opening(job) = queue.try_recv()? else {
        panic!("missing curtain job")
    };
    assert!(delivered(&mut peer)?.is_empty());
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(saved(&scene)?, (false, false, 8));
    assert_eq!(delivered(&mut peer)?, [observed!("curtain-closed")]);
    let output = &mut Vec::new();
    scene
        .viewer
        .delivery
        .poll(&scene.viewer.tracks, &mut wire, output, 1)?;
    let Datagram::Data { records, .. } = Datagram::decode(&output[0])? else {
        panic!("missing private result")
    };
    assert!(matches!(records[0].delivery,Delivery::Ordered{order,..} if order.channel.0==1));
    assert_eq!(records[0].body, observed!("curtain-done"));
    assert_eq!(delivered(&mut scene.viewer)?, [observed!("curtain-closed")]);
    assert!(scene.hub.dispatch(OWNER, &action).is_err());
    TIMELINE.with_borrow(|v|assert!(matches!(v.as_slice(),[
        Notice::Started(_,time),Notice::Applied(Event {session:OWNER,action:Action::Curtain{open:false,..}})
    ] if time.is_zero())));
    Ok(())
}

/// Checks vetoes, exact cancellation, range loss and revision mismatch.
///
/// # Errors
///
/// Propagates fixture, SQL, worker and routing failures.
///
/// # Panics
///
/// Fails on leaked success, repeated authorization or any partial position change.
#[test]
fn curtain_rejection_never_leaks_a_success() -> anyhow::Result<()> {
    for cause in ["veto", "cancel", "move", "revision", "depart"] {
        let (mut scene, mut peer) = setup()?;
        let (jobs, mut queue) = mpsc::channel(1);
        let action = request(true);
        if cause == "veto" {
            Arc::get_mut(&mut scene.hub.events)
                .unwrap()
                .before(2, |_, _| Decision::Cancel);
        }
        scene.hub.dispatch(OWNER, &action)?;
        match cause {
            "cancel" => scene
                .hub
                .dispatch(OWNER, &Packet::Cancel(ActionId(140)).encode()?)?,
            "move" => scene.hub.members.get_mut(&OWNER).unwrap().position[0] -= 1.0,
            "depart" => scene.hub.leave(OWNER),
            "revision" => {
                scene
                    .db
                    .execute("UPDATE window_controls SET revision=8", [])?;
            }
            _ => {}
        }
        scene.hub.settle_windows(&jobs, 17);
        if cause == "revision" {
            let Work::Opening(job) = queue.try_recv()? else {
                panic!("missing curtain job")
            };
            job.run(&mut scene.db);
            scene.hub.settle_windows(&jobs, 17);
        }
        assert!(!scene.hub.windows.timed(OWNER));
        assert!(queue.is_empty() && delivered(&mut peer)?.is_empty());
        assert_eq!(
            saved(&scene)?,
            (false, true, if cause == "revision" { 8 } else { 7 })
        );
        assert!(scene.hub.dispatch(OWNER, &action).is_err());
        TIMELINE.with_borrow(|v| match cause {
            "veto" => assert!(matches!(v.as_slice(), [Notice::Cancelled(_)])),
            "cancel" => assert!(matches!(
                v.as_slice(),
                [Notice::Started(_, _), Notice::Cancelled(_)]
            )),
            "depart" => assert!(matches!(
                v.as_slice(),
                [
                    Notice::Started(_, _),
                    Notice::Cancelled(_),
                    Notice::Left(OWNER)
                ]
            )),
            _ => assert!(matches!(
                v.as_slice(),
                [Notice::Started(_, _), Notice::Rejected(_)]
            )),
        });
    }
    Ok(())
}

/// Tests all trusted state predicates and independence of a different reset.
///
/// # Errors
///
/// Propagates database or corruption injection failures.
///
/// # Panics
///
/// Fails if an invalid record can enable an interaction.
#[test]
fn opening_activation_rejects_bad_state() -> anyhow::Result<()> {
    let (scene, _) = setup()?;
    scene
        .db
        .execute_batch("PRAGMA ignore_check_constraints=ON")?;
    for fields in [
        "x=10719",
        "object_index=2",
        "open=2",
        "health=49",
        "locked=1",
        "perma_locked=1",
        "alarmed=1",
        "barricaded=1",
        "curtain_open=NULL",
        "curtain_open=2",
        "curtain_locked=1",
        "curtain_barricaded=1",
        "revision=-1",
    ] {
        scene.db.execute("SAVEPOINT corrupt", [])?;
        scene
            .db
            .execute(&format!("UPDATE window_controls SET {fields}"), [])?;
        assert!(Changes::load(&scene.db, 17).is_err(), "{fields}");
        assert!(!Changes::load(&scene.db, 18)?.has_snapshots());
        scene
            .db
            .execute_batch("ROLLBACK TO corrupt; RELEASE corrupt;")?;
    }
    Ok(())
}

/// Checks queued playback across an impact and a subsequent independent curtain toggle.
///
/// # Errors
///
/// Propagates setup, routing, worker and delivery errors.
///
/// # Panics
///
/// Fails on a stale intact projection, missing glass, lost curtain or accepted reopening.
#[test]
fn managed_strike_keeps_curtain_and_retires_only_the_pane() -> anyhow::Result<()> {
    let (mut scene, mut peer) = setup()?;
    let (jobs, mut queue) = mpsc::channel(1);
    let strike = at_pane(10720, 10630, 3);
    scene.hub.dispatch(OWNER, &strike)?;
    let mut competing = request(true);
    competing[46..48].copy_from_slice(&8_i16.to_be_bytes());
    assert!(scene.hub.dispatch(PEER, &competing).is_err());
    std::thread::sleep(Duration::from_millis(710));
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = queue.try_recv()? else {
        panic!("missing strike")
    };
    let refresh = ChunkObjectStateRequest {
        chunks: vec![[1340, 1328], [1339, 1328]],
    }
    .encode()?;
    scene.hub.dispatch(PEER, &refresh)?;
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    let [mut smash, mut glass] = pair();
    smash[4..14].copy_from_slice(&strike[55..65]);
    glass[3..7].copy_from_slice(&10719_i32.to_be_bytes());
    glass[7..11].copy_from_slice(&10630_i32.to_be_bytes());
    let mut curtain = observed!("curtain-closed").to_vec();
    curtain[17] = 1;
    let expected = [smash, glass, curtain];
    assert_eq!(delivered(&mut peer)?, expected);
    assert_eq!(saved(&scene)?, (false, true, 8));
    assert_ne!(scene.saved()?.health(), [100.0; 17]);
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.dispatch(PEER, &refresh)?;
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut peer)?, expected);
    let mut reopen = request(false);
    reopen[3] = 5;
    assert!(scene.hub.dispatch(OWNER, &reopen).is_err());
    let mut toggle = request(true);
    toggle[3] = 6;
    scene.hub.dispatch(OWNER, &toggle)?;
    scene.hub.settle_windows(&jobs, 17);
    let Work::Opening(job) = queue.try_recv()? else {
        panic!("missing curtain change")
    };
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut peer)?, [observed!("curtain-closed")]);
    assert_eq!(saved(&scene)?, (false, false, 9));
    assert!(!Changes::load(&scene.db, 17)?.is_empty());
    Ok(())
}

/// Confirms a bed still suppresses glass and an open pane cannot take a strike.
///
/// # Errors
///
/// Propagates fixture, transaction and delivery failures.
///
/// # Panics
///
/// Fails on a phantom landing, active open-pane strike or invalid restart.
#[test]
fn managed_strike_over_bed_requires_closed_pane() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    scene.db.execute(
        "INSERT INTO window_controls VALUES(17,10722,10569,2,1,50,0,0,0,0,NULL,0,0,7)",
        [],
    )?;
    for member in scene.hub.members.values_mut() {
        member.position = [10722.5, 10569.5, 0.0];
    }
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    let mut strike = at_pane(10722, 10569, 2);
    scene.hub.dispatch(OWNER, &strike)?;
    assert!(!scene.hub.windows.timed(OWNER));
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, reject_action(ActionId(strike[3]), OnlineId(4))?.to_vec())]
    );
    scene.db.execute("UPDATE window_controls SET open=0", [])?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    strike[3] += 1;
    scene.hub.dispatch(OWNER, &strike)?;
    finish_strike(&mut scene)?;
    let [mut smash, _] = pair();
    smash[4..14].copy_from_slice(&strike[55..65]);
    assert_eq!(delivered(&mut peer)?, [smash]);
    assert!(!Changes::load(&scene.db, 17)?.is_empty());
    scene
        .db
        .execute("UPDATE window_controls SET health=50", [])?;
    assert!(Changes::load(&scene.db, 17).is_err());
    Ok(())
}

/// Verifies rollback when another writer changed the closed control before a paired impact.
///
/// # Errors
///
/// Propagates fixture, request, database and observer delivery failures.
///
/// # Panics
///
/// Fails on partial damage, duplicated observation or loss of the intact projection.
#[test]
fn managed_strike_stale_revision_rolls_back_both_halves() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    scene.db.execute(
        "INSERT INTO window_controls VALUES(17,10767,10277,2,0,50,0,0,0,0,NULL,0,0,7)",
        [],
    )?;
    for member in scene.hub.members.values_mut() {
        member.position = [10767.5, 10277.5, 0.0];
    }
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    let [mut smash, mut glass] = pair();
    smash[6..10].copy_from_slice(&10767_i32.to_be_bytes());
    smash[10..14].copy_from_slice(&10277_i32.to_be_bytes());
    glass[3..7].copy_from_slice(&10767_i32.to_be_bytes());
    glass[7..11].copy_from_slice(&10276_i32.to_be_bytes());
    scene.hub.dispatch(OWNER, &glass)?;
    scene.hub.dispatch(OWNER, &smash)?;
    let (jobs, mut queue) = mpsc::channel(1);
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = queue.try_recv()? else {
        panic!("missing paired impact")
    };
    scene
        .db
        .execute("UPDATE window_controls SET revision=8", [])?;
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut peer)?.is_empty());
    let health: i32 = scene
        .db
        .query_row("SELECT health FROM window_controls", [], |row| row.get(0))?;
    assert_eq!(health, 50);
    let restored = Changes::load(&scene.db, 17)?;
    assert!(restored.is_empty() && restored.has_snapshots());
    TIMELINE.with_borrow(|v| assert!(matches!(v.as_slice(), [Notice::Rejected(_)])));
    Ok(())
}
