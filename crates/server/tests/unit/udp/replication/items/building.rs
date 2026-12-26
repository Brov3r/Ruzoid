//! Source-derived actions through the tick owner, SQLite and ordered transport.

use super::*;
use crate::{events::Decision, udp::replication::windows::Changes};
use world::geometry::{collision, edits::Shape};

/// A clean west wall with verified standing space on either side.
const WALL: [u16; 2] = [10771, 10272];
/// A west door with the last ordinal on its square.
const DOOR: [u16; 2] = [10772, 10270];

/// Returns the center of a surveyed ground `tile`.
fn center(tile: [u16; 2]) -> [f32; 3] {
    [f32::from(tile[0]) + 0.5, f32::from(tile[1]) + 0.5, 0.]
}

/// Returns the terrain key of a surveyed ground `tile`.
fn point(tile: [u16; 2]) -> [i32; 3] {
    [i32::from(tile[0]), i32::from(tile[1]), 0]
}

/// Creates an admitted carpenter at `tile` with `level` Woodwork and registered tools.
///
/// # Errors
///
/// Propagates fixture, definition, character or database failures.
///
/// # Panics
///
/// Requires the fixture account and an unshared event manager.
fn supplied(tile: [u16; 2], level: i32) -> anyhow::Result<Scene> {
    let mut scene = Scene::new()?;
    let request = CreatePlayer::decode(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/create-player.bin"
    )))?;
    let definitions = &mut scene.definitions;
    let registry = &crate::test_registry::registry().definitions;
    for name in ["Hammer", "Sledgehammer", "Plank"] {
        definitions
            .clothing
            .insert(name.to_owned(), registry.clothing[name].clone());
    }
    definitions.register_plain("Nails", 3186, 50)?;
    definitions
        .professions
        .get_mut(request.profession)
        .unwrap()
        .boosts
        .push(("Woodwork".to_owned(), level));
    let bytes = character::initial(&request, POSITION, definitions)?;
    let mut inv = Inventory::from_character(&bytes, definitions)?;
    let mut id = 700;
    for (name, count) in [
        ("Hammer", 1),
        ("Sledgehammer", 1),
        ("Plank", 6),
        ("Nails", 12),
    ] {
        for _ in 0..count {
            inv.insert(Clothing::loot(ItemId(id), name, definitions)?)?;
            id += 1;
        }
    }
    inv.equip(ItemId(700), Hand::Primary)?;
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1",
        [inv.to_character()?],
    )?;
    profiles::restore_inventory(&scene.db, 17, definitions)?;
    let member = scene.hub.members.get_mut(&OWNER).unwrap();
    member.inventory = Some((PlayerId(1), inv));
    member.position = center(tile);
    scene.hub.items.definitions = Some(registry.clone());
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.windows.mapped = true;
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|notice| TIMELINE.with_borrow_mut(|v| v.push(notice)));
    Ok(scene)
}

/// Builds a source-derived ID 123 proposal for `tile` with `name`, `face` and `reference`.
///
/// # Panics
///
/// Requires short test entity names.
fn build(reference: u8, tile: [u16; 2], name: &str, face: u8) -> Vec<u8> {
    let mut out = vec![0x86, 0, 123, reference, 1, 0, 0];
    for coord in [f32::from(tile[0]), f32::from(tile[1]), 0.] {
        out.extend(coord.to_be_bytes());
    }
    out.extend([u8::from(matches!(face, 2 | 4)), 0, 0]);
    out.extend(b"\0\0\0\x03\x01\0\x04Type\x01\0\x10ISBuildIsoEntity\x01\0\x04Name\x01");
    let len = u16::try_from(name.len()).unwrap().to_be_bytes();
    out.extend(len);
    out.extend(name.as_bytes());
    out.extend(
        b"\x01\0\x09Arguments\x04\0\0\0\x04\x01\0\x09character\x08\0\x04\0\x01\0\x0aobjectInfo\x12",
    );
    out.extend(len);
    out.extend(name.as_bytes());
    out.extend(b"\x01\0\x07nSprite\x02");
    out.extend(f64::from(face).to_be_bytes());
    out.extend(b"\x01\0\x0acontainers\x1a\0\0\0\x01\x09\x07\0\0");
    out
}

/// Encodes demolition or plank recovery at `tile` and `index` for `reference`.
///
/// # Panics
///
/// Requires a short constructor name.
fn timed(reference: u8, tile: [u16; 2], index: i16, demolition: bool) -> Vec<u8> {
    let name = if demolition {
        "ISDestroyStuffAction"
    } else {
        "ISUnbarricadeAction"
    };
    let mut out = vec![
        0x86,
        0,
        122,
        reference,
        1,
        0,
        0,
        0,
        u8::try_from(name.len()).unwrap(),
    ];
    out.extend(name.as_bytes());
    out.extend([0, 0, 0, 0, 0, if demolition { 3 } else { 2 }]);
    out.extend(b"\x01\0\x09character\x08\0\x04\0\x01\0\x04item\x07\x01");
    out.extend(index.to_be_bytes());
    out.extend(i32::from(tile[0]).to_be_bytes());
    out.extend(i32::from(tile[1]).to_be_bytes());
    out.push(0);
    if demolition {
        out.extend(b"\x01\0\x0dcornerCounter\x02");
        out.extend((-1_f64).to_be_bytes());
    }
    out
}

/// Checks the west edge of `tile` against committed collision in `scene`.
fn crosses(scene: &Scene, tile: [u16; 2]) -> bool {
    collision::walk(center(tile), center([tile[0] - 1, tile[1]]), |p| {
        scene.hub.surface(p)
    })
}

/// Counts remaining root instances of `name` in `scene`.
fn count(scene: &Scene, name: &str) -> usize {
    scene
        .live()
        .items()
        .iter()
        .filter(|v| v.garment().kind == name)
        .count()
}

/// Checks the staged `body` and commits only once, returning private and local packets.
///
/// # Errors
///
/// Propagates request, worker or transport failures in `scene`.
///
/// # Panics
///
/// Fails on an acceptance with no pending transaction or a duplicate start.
fn execute(scene: &mut Scene, body: &[u8]) -> anyhow::Result<Vec<(u8, Vec<u8>)>> {
    scene.hub.dispatch(OWNER, body)?;
    assert!(scene.hub.items.pending.contains_key(&OWNER));
    assert!(scene.hub.dispatch(OWNER, body).is_err());
    scene.commit()?;
    let result = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(result.first().unwrap().1[4], 2);
    assert_eq!(result.last().unwrap().1[4], 3);
    assert!(scene.hub.dispatch(OWNER, body).is_err());
    Ok(result)
}

/// Breaks a static wall, builds a frame, upgrades it, restarts and demolishes again.
///
/// # Errors
///
/// Propagates character, storage, transport or setup failures.
///
/// # Panics
///
/// Fails on premature collision changes, wrong costs, replay drift or unknown replies.
#[test]
fn build_wall_and_restart() -> anyhow::Result<()> {
    let mut scene = supplied(WALL, 6)?;
    assert!(!crosses(&scene, WALL));
    let start = timed(1, WALL, 1, true);
    scene.hub.dispatch(OWNER, &start)?;
    assert!(!crosses(&scene, WALL));
    scene.commit()?;
    let removed = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(
        removed.iter().map(|(_, b)| b[2]).collect::<Vec<_>>(),
        [122, 132, 122]
    );
    assert!(crosses(&scene, WALL));
    assert!(
        scene
            .hub
            .windows
            .clear_reach(center(WALL), center([WALL[0] - 1, WALL[1]]))
    );
    let frame = execute(&mut scene, &build(2, WALL, "WoodenWallFrame", 1))?;
    assert_eq!(
        frame.iter().map(|(_, b)| b[2]).collect::<Vec<_>>(),
        [123, 129, 126, 126, 126, 126, 123]
    );
    assert!(scene.hub.surface(point(WALL)).unwrap().tile.hoppable_west);
    assert!(!crosses(&scene, WALL));
    let solid = execute(&mut scene, &build(3, WALL, "WoodenWallLvl3", 1))?;
    assert_eq!(solid[1].1[2], 132);
    assert_eq!(solid[2].1[2], 129);
    assert_eq!(count(&scene, "Base.Plank"), 2);
    assert_eq!(count(&scene, "Base.Nails"), 6);
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.windows.mapped = true;
    assert!(!crosses(&scene, WALL));
    assert!(scene.hub.surface(point(WALL)).unwrap().tile.west);
    assert!(
        !scene
            .hub
            .windows
            .clear_reach(center(WALL), center([WALL[0] - 1, WALL[1]]))
    );
    assert_eq!(
        scene.hub.windows.edits.at(point(WALL)).unwrap().shape,
        Shape::Wall {
            level: 3,
            health: 770
        }
    );
    assert!(
        Changes::load(&scene.db, 18)?
            .edits
            .at(point(WALL))
            .is_none()
    );
    let (jobs, _) = mpsc::channel(1);
    for pass in 0..2 {
        scene.hub.visible_floor(OWNER, None);
        scene.hub.settle_windows(&jobs, 17);
        let playback = drain(&mut scene.viewer, &mut transport()?)?;
        let ids = playback.iter().map(|(_, b)| b[2]).collect::<Vec<_>>();
        assert_eq!(ids, if pass == 0 { vec![132, 129] } else { vec![] });
    }
    execute(&mut scene, &timed(4, WALL, 1, true))?;
    assert!(crosses(&scene, WALL));
    assert_eq!(count(&scene, "Base.Sledgehammer"), 1);
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.iter().filter(|n| matches!(n, Notice::Applied(_))).count(),
            4
        )
    });
    Ok(())
}

/// Starts a new simulation at `tile` after `scene` has completed a group of actions.
///
/// Each connected generation keeps its own one-second rate budget. This
/// also requires that a fresh generation gets one complete board stack.
///
/// # Errors
///
/// Propagates reload and replay errors.
///
/// # Panics
///
/// Fails on duplicate placements or a partial health update before the introduction.
fn rejoin(scene: &mut Scene, tile: [u16; 2]) -> anyhow::Result<()> {
    let inventory = scene.saved()?;
    let definitions = scene.hub.items.definitions.clone();
    scene.hub.leave(OWNER);
    scene.hub = Hub::default();
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.windows.mapped = true;
    scene.hub.items.definitions = definitions;
    let (mut presence, viewer) =
        Presence::pair(OnlineId(4), "Owner", 13, inventory.appearance()?, 16);
    presence.inventory = Some((PlayerId(1), inventory));
    scene.viewer = viewer;
    scene.hub.enter(OWNER, center(tile), presence);
    let (jobs, _) = mpsc::channel(1);
    scene.hub.settle_windows(&jobs, 17);
    let intro = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(intro.len(), 1);
    assert_eq!(&intro[0].1[..5], &[0x86, 0, 129, 1, 27]);
    Ok(())
}

/// Installs planks on both sides, updates health, returns wood and removes each slot.
///
/// # Errors
///
/// Propagates setup, action, storage or delivery failures.
///
/// # Panics
///
/// Fails if a side owns the wrong slot, a replay reuses an ordinal or nails are refunded.
#[test]
fn barricade_sides_and_recovery() -> anyhow::Result<()> {
    let mut scene = supplied(DOOR, 2)?;
    let host = point(DOOR);
    let far = [DOOR[0] - 1, DOOR[1]];
    let target = Object {
        square: Square {
            x: host[0],
            y: host[1],
            z: 0,
        },
        index: 3,
    };
    for id in 1..=4 {
        let messages = execute(&mut scene, &build(id, DOOR, "BarricadePlanks", 1))?;
        let (channel, body) = &messages[1];
        assert_eq!(
            (*channel, body[2]),
            if id == 1 { (1, 129) } else { (0, 200) }
        );
    }
    rejoin(&mut scene, DOOR)?;
    scene
        .hub
        .dispatch(OWNER, &build(5, DOOR, "BarricadePlanks", 1))?;
    assert!(!scene.hub.items.has_pending(OWNER));
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?[0].1,
        [0x86, 0, 123, 5, 0, 0, 4]
    );
    scene.hub.members.get_mut(&OWNER).unwrap().position = center(far);
    execute(&mut scene, &build(6, far, "BarricadePlanks", 3))?;
    assert_eq!(
        scene.hub.windows.edits.at(point(far)).unwrap().shape,
        Shape::Boards {
            opposite: true,
            planks: [1100, 0, 0, 0]
        }
    );
    let away = execute(&mut scene, &timed(7, DOOR, 3, false))?;
    assert_eq!(away[1].1[2], 132);
    assert!(scene.hub.windows.edits.boarded(target));
    scene.hub.members.get_mut(&OWNER).unwrap().position = center(DOOR);
    for id in 8..=11 {
        if id == 10 {
            rejoin(&mut scene, DOOR)?;
        }
        let messages = execute(&mut scene, &timed(id, DOOR, 3, false))?;
        assert_eq!(messages[1].1[2], if id == 11 { 132 } else { 200 });
    }
    assert_eq!(count(&scene, "Base.Plank"), 6);
    assert_eq!(count(&scene, "Base.Nails"), 2);
    assert!(!Changes::load(&scene.db, 17)?.edits.boarded(target));
    Ok(())
}

/// Checks veto, invalid edit, valid mutation, cancellation, stale movement and rollback.
///
/// # Errors
///
/// Propagates setup, storage or delivery failures.
///
/// # Panics
///
/// Requires one observation for each final decision and unchanged geometry and costs.
#[test]
fn construction_policy_and_failure() -> anyhow::Result<()> {
    let tile = [10770, 10271];
    let mut scene = supplied(tile, 6)?;
    let before = scene.live().to_character()?;
    let events = Arc::get_mut(&mut scene.hub.events).unwrap();
    events.before(3, |event, edit| {
        let (Action::Construction { reference, .. }, Edit::Duration(duration)) =
            (event.action, edit)
        else {
            panic!("wrong action")
        };
        assert_eq!(**duration, Duration::from_secs(2));
        if reference.0 == 1 {
            return Decision::Cancel;
        }
        **duration = if reference.0 == 2 {
            Duration::from_nanos(10_000_001)
        } else {
            Duration::from_millis(300)
        };
        Decision::Allow
    });
    events.before(-3, |_, edit| {
        if let Edit::Duration(duration) = edit {
            **duration = Duration::from_secs(2);
        }
        Decision::Allow
    });
    for id in 1..=5 {
        scene.hub.members.get_mut(&OWNER).unwrap().position = center(tile);
        let body = build(id, tile, "WoodenWallFrame", 1);
        assert!(scene.hub.dispatch(SessionId(88), &body).is_err());
        scene.hub.dispatch(OWNER, &body)?;
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
        if id == 3 {
            scene
                .hub
                .dispatch(OWNER, &Packet::Cancel(ActionId(id)).encode()?)?;
        }
        if id == 4 {
            scene.hub.members.get_mut(&OWNER).unwrap().position = POSITION;
            let (tx, mut rx) = mpsc::channel(1);
            scene.expire(&tx);
            assert!(rx.try_recv().is_err());
        }
        if id == 5 {
            scene.db.execute_batch("CREATE TRIGGER reject_board BEFORE INSERT ON building_edits BEGIN SELECT RAISE(ABORT,'test'); END;")?;
            scene.commit()?;
        }
        let replies = drain(&mut scene.viewer, &mut transport()?)?;
        if id >= 3 {
            assert_eq!(&replies[0].1[7..], 300_i64.to_be_bytes());
        }
        if id != 3 {
            assert_eq!(replies.last().unwrap().1, [0x86, 0, 123, id, 0, 0, 4]);
        }
        assert!(!scene.hub.items.has_pending(OWNER));
    }
    assert_eq!(scene.saved()?.to_character()?, before);
    assert_eq!(scene.live().to_character()?, before);
    assert!(scene.hub.windows.edits.at(point(tile)).is_none());
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.iter()
                .filter(|n| matches!(n, Notice::Cancelled(_)))
                .count(),
            2
        );
        assert_eq!(
            v.iter()
                .filter(|n| matches!(n, Notice::Rejected(_)))
                .count(),
            3
        );
        assert_eq!(
            v.iter()
                .filter(|n| matches!(n, Notice::Started(..)))
                .count(),
            3
        );
    });
    Ok(())
}

/// A fresh frame needs the exact caller, level, floor and costs, then disappears cleanly.
///
/// # Errors
///
/// Propagates fixture, transaction and delivery errors.
///
/// # Panics
///
/// Fails on remote edits, a skipped stage, free placement or an erroneous removal marker.
#[test]
fn empty_floor_frame_and_demolition() -> anyhow::Result<()> {
    let tile = [10770, 10271];
    let mut scene = supplied(tile, 2)?;
    for (id, request) in [
        (1, build(1, DOOR, "WoodenWallFrame", 1)),
        (2, build(2, tile, "WoodenWallLvl1", 1)),
        (3, timed(3, tile, 0, true)),
        (4, build(4, tile, "WoodenWallFrame", 3)),
    ] {
        scene.hub.dispatch(OWNER, &request)?;
        assert!(!scene.hub.items.has_pending(OWNER));
        let reply = drain(&mut scene.viewer, &mut transport()?)?;
        assert_eq!(reply, [(1, vec![0x86, 0, request[2], id, 0, 0, 4])]);
    }
    assert_eq!(count(&scene, "Base.Plank"), 6);
    let insert = execute(&mut scene, &build(5, tile, "WoodenWallFrame", 1))?;
    assert_eq!(&insert[1].1[5..9], 91236_i32.to_be_bytes());
    assert_eq!(
        scene.hub.windows.edits.at(point(tile)).unwrap().shape,
        Shape::Wall {
            level: 0,
            health: 90
        }
    );
    let remove = execute(&mut scene, &timed(6, tile, 1, true))?;
    assert_eq!(remove[1].1[2], 132);
    assert!(
        Changes::load(&scene.db, 17)?
            .edits
            .at(point(tile))
            .is_none()
    );
    assert_eq!(count(&scene, "Base.Plank"), 4);
    assert_eq!(count(&scene, "Base.Nails"), 10);
    Ok(())
}

/// A south-facing board guards a north window and blocks its original timed action.
///
/// # Errors
///
/// Propagates fixture, storage or delivery errors.
///
/// # Panics
///
/// Fails on a wrong reference, a shifted pane or an inconsistent side.
#[test]
fn window_opposite_side_guards_original_object() -> anyhow::Result<()> {
    let tile = [10764, 10311];
    let far = [tile[0], tile[1] - 1];
    let owner = point(tile);
    let mut scene = supplied(far, 0)?;
    let messages = execute(&mut scene, &build(1, far, "BarricadePlanks", 4))?;
    assert_eq!(&messages[1].1[..6], &[0x86, 0, 129, 1, 27, 4]);
    let row = scene.hub.windows.edits.at(point(far)).unwrap();
    assert_eq!((row.host, row.index, row.ordinal()), (owner, 2, Some(1)));
    assert!(scene.hub.windows.edits.at(owner).is_none());
    let mut toggle = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/window-toggle.bin"
    ))
    .to_vec();
    toggle[3] = 2;
    toggle[59..61].copy_from_slice(&2_i16.to_be_bytes());
    toggle[61..65].copy_from_slice(&owner[0].to_be_bytes());
    toggle[65..69].copy_from_slice(&owner[1].to_be_bytes());
    scene.hub.dispatch(OWNER, &toggle)?;
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, vec![0x86, 0, 122, 2, 0, 0, 4])]
    );
    assert!(!scene.hub.windows.timed(OWNER));
    execute(&mut scene, &timed(3, tile, 2, false))?;
    assert!(scene.hub.windows.edits.at(point(far)).is_none());
    Ok(())
}
