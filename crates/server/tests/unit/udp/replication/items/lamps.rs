//! Catalog-bound reliable lamp settings through the current visibility queue.

use super::*;
use protocol::objects::Object;

/// Drains the bounded per-tick queue until every currently visible entry is delivered.
///
/// # Errors
///
/// Propagates an invalid transport projection.
///
/// # Panics
///
/// Fails on excessive fan-out, non-convergence or unintended database work.
fn nearby_reports(hub: &mut Hub, viewer: &mut Viewer) -> anyhow::Result<Vec<Vec<u8>>> {
    let (jobs, pending) = mpsc::channel(1);
    let mut messages = Vec::new();
    for _ in 0..16 {
        hub.settle_windows(&jobs, 17);
        let batch = delivered(viewer)?;
        assert!(pending.is_empty() && batch.len() <= 4);
        if batch.is_empty() {
            messages.sort();
            return Ok(messages);
        }
        messages.extend(batch);
    }
    panic!("lamp queue did not drain");
}

/// A real window commit and a map lamp replay share the late-join queue.
///
/// # Errors
///
/// Propagates valid activation, transaction, restoration and transport errors.
///
/// # Panics
///
/// Fails if attaching the catalog hides a saved pane, loses its glass,
/// grants a missing-bulb report or sends the lamps from distant houses.
#[test]
fn table_lamp_and_window_restore() -> anyhow::Result<()> {
    let (mut scene, _peer) = room()?;
    let (jobs, mut pending) = mpsc::channel(1);
    for body in pair() {
        scene.hub.dispatch(OWNER, &body)?;
    }
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = pending.try_recv()? else {
        panic!("missing window write")
    };
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    let lamps = &crate::test_registry::registry().lamps;
    let mut hub = Hub {
        windows: Changes::load(&scene.db, 17)?.with_lamps(lamps),
        ..Hub::default()
    };
    let (presence, mut viewer) =
        Presence::pair(OnlineId(12), "Late", 13, scene.live().appearance()?, 16);
    let visitor = SessionId(153);
    hub.enter(visitor, HOST, presence);
    let messages = nearby_reports(&mut hub, &mut viewer)?;
    assert_eq!(messages.len(), 21);
    assert_eq!(&messages[..2], &pair());
    assert!(
        messages[2..]
            .iter()
            .all(|body| body.starts_with(&[0x86, 0, 214]))
    );
    let missing = Response::Lamp {
        object: Object {
            square: Square {
                x: 10772,
                y: 10274,
                z: 0,
            },
            index: 3,
        },
        flags: [false, true, false, false],
        values: [0.0, 0.00025, 0.0, 0.0, 0.0],
    }
    .encode()?;
    assert!(hub.dispatch(visitor, &missing).is_err());
    hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut viewer)?.is_empty() && pending.is_empty());
    Ok(())
}

/// Checks the complete indexed range, all four original addresses and a real action.
///
/// # Errors
///
/// Propagates catalog, lamp and request codec failures.
///
/// # Panics
///
/// Fails if a lamp moves, loses its installed bulb or changes primary color.
#[test]
fn table_lamp_catalog() -> anyhow::Result<()> {
    let registry = crate::test_registry::registry();
    assert_eq!(registry.lamps.len(), 4016);
    let mut unique = HashSet::new();
    for lamp in registry.lamps.iter() {
        assert!(unique.insert(lamp.square));
        assert_eq!(&lamp.body[..4], &[0x86, 0, 214, 1]);
        let index = i16::from_be_bytes([lamp.body[4], lamp.body[5]]);
        let Square { x, y, z } = lamp.square;
        assert_eq!(
            world::storage::lookup([x, y, i32::from(z)], index - 1, 0)
                .unwrap()
                .profile,
            world::loot::Profile::Dresser
        );
    }
    for square in [
        Square {
            x: 48,
            y: 9426,
            z: 1,
        },
        Square {
            x: 2616,
            y: 14456,
            z: -1,
        },
    ] {
        assert!(unique.contains(&square));
    }
    for (x, y, rgb) in [
        (10771, 10273, [240, 240, 200]),
        (10772, 10274, [181, 45, 70]),
        (11306, 6668, [240, 240, 200]),
        (5738, 5265, [50, 80, 150]),
    ] {
        let square = Square { x, y, z: 0 };
        let lamp = registry
            .lamps
            .iter()
            .find(|row| row.square == square)
            .unwrap();
        let expected = Object { square, index: 3 }.table_lamp(rgb)?;
        assert_eq!(&*lamp.body, &expected);
    }
    let source = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/bulb-remove.bin"
    ));
    let request = Packet::decode(source, Source::Client)?
        .object_action(OnlineId(4))?
        .unwrap();
    assert_eq!(request.index, 3);
    Ok(())
}

/// Tests entry, coalescing, a nearby approach, request limits and stale departures.
///
/// # Errors
///
/// Propagates fixture, request, durable state and delivery failures.
///
/// # Panics
///
/// Fails on unsolicited remote settings, an extra decision, altered inventory
/// or replay to a departed generation.
#[test]
fn table_lamp_replay() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let before = scene.saved()?.to_character()?;
    let registry = crate::test_registry::registry();
    scene.hub.windows = Changes::load(&scene.db, 17)?.with_lamps(&registry.lamps);
    let (jobs, pending) = mpsc::channel(1);
    let key = [1346, 1284];
    let request = ChunkObjectStateRequest {
        chunks: vec![key, key, [1413, 833]],
    }
    .encode()?;
    let mut expected: Vec<_> = registry
        .lamps
        .iter()
        .filter(|lamp| chunk(lamp.square) == key.map(i32::from))
        .map(|lamp| lamp.body.to_vec())
        .collect();
    expected.sort();
    assert_eq!(expected.len(), 2);
    scene.hub.visible_floor(OWNER, None);
    scene.hub.dispatch(OWNER, &request)?;
    let mut visible: Vec<_> = registry
        .lamps
        .iter()
        .filter(|lamp| in_floor_window(&scene.hub.members[&OWNER], lamp.square))
        .map(|lamp| lamp.body.to_vec())
        .collect();
    visible.sort();
    assert_eq!(visible.len(), 19);
    assert_eq!(nearby_reports(&mut scene.hub, &mut scene.viewer)?, visible);
    assert!(delivered(&mut peer)?.is_empty());
    scene.hub.visible_floor(OWNER, Some(HOST));
    scene.hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut scene.viewer)?.is_empty());
    scene.hub.dispatch(OWNER, &request)?;
    scene.hub.dispatch(OWNER, &request)?;
    scene.hub.settle_windows(&jobs, 17);
    assert_eq!(delivered(&mut scene.viewer)?, expected);
    let old = [10768.5, 10276.5 - 64.0, 0.0];
    scene.hub.members.get_mut(&PEER).unwrap().position = old;
    scene.hub.dispatch(PEER, &request)?;
    scene.hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut peer)?.is_empty());
    scene.hub.members.get_mut(&PEER).unwrap().position = HOST;
    scene.hub.visible_floor(PEER, Some(old));
    let old_center = floor_center(old);
    let mut crossed: Vec<_> = registry
        .lamps
        .iter()
        .filter(|lamp| {
            let [x, y] = chunk(lamp.square);
            in_floor_window(&scene.hub.members[&PEER], lamp.square)
                && ((x - old_center[0]).abs() > 6 || (y - old_center[1]).abs() > 6)
        })
        .map(|lamp| lamp.body.to_vec())
        .collect();
    crossed.sort();
    assert!(expected.iter().all(|body| crossed.contains(body)));
    assert_eq!(nearby_reports(&mut scene.hub, &mut peer)?, crossed);
    assert!(scene.hub.dispatch(PEER, &expected[0]).is_err());
    scene.hub.dispatch(PEER, &request)?;
    assert!(pending.is_empty());
    assert_eq!(scene.saved()?.to_character()?, before);
    TIMELINE.with_borrow(|events| assert!(events.is_empty()));
    scene.hub.leave(PEER);
    scene.hub.settle_windows(&jobs, 17);
    assert!(delivered(&mut peer)?.is_empty());
    Ok(())
}
