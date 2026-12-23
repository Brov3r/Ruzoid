//! Cold access, authorization and durable map loot without operator setup.

use super::*;

/// One base wardrobe in the Build 42.23.0 address set.
const WARDROBE: StationKey = StationKey {
    square: Square {
        x: 10605,
        y: 9964,
        z: 1,
    },
    object: 1,
    index: 0,
};

/// Independent primary-player ID 134 request, derived from the source layout.
const OPEN: &[u8] = &[
    0x86, 0, 134, 0, 0, 4, 0, 0, 41, 109, 0, 0, 38, 236, 1, 0, 1, 0, 0,
];

/// Opens an isolated world with the production registry and a one-item wardrobe.
///
/// # Errors
///
/// Propagates fixture, definition, admission and storage failures.
///
/// # Panics
///
/// Fails if no single-item roll is possible or actor membership is missing.
fn populated() -> anyhow::Result<(Scene, Viewer)> {
    let mut scene = Scene::new()?;
    scene.definitions = crate::wardrobe::dictionary()?.1;
    let request = CreatePlayer::decode(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/create-player.bin"
    )))?;
    let bytes = character::initial(&request, POSITION, &scene.definitions)?;
    let inventory = Inventory::from_character(&bytes, &scene.definitions)?;
    let member = scene.hub.members.get_mut(&OWNER).unwrap();
    member.inventory = Some((PlayerId(1), inventory));
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1",
        [bytes],
    )?;
    crate::bootstrap::restore(&scene.db)?;
    let seed = (0_i64..128)
        .map(|i| (i << 32) + 17)
        .find(|seed| {
            world::loot::roll(
                seed.cast_unsigned(),
                [10605, 9964, 1],
                1,
                0,
                world::loot::Profile::Wardrobe,
                25,
            )
            .len()
                == 1
        })
        .unwrap();
    scene.db.execute("UPDATE world_state SET seed=?1", [seed])?;
    let peer = second(&mut scene, PEER)?;
    for member in scene.hub.members.values_mut() {
        member.position = [10605.5, 9964.5, 1.0];
    }
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|n| TIMELINE.with_borrow_mut(|v| v.push(n)));
    Ok((scene, peer))
}

/// Executes exactly one shared request in `scene` and polls its result.
///
/// # Errors
///
/// Propagates channel errors.
///
/// # Panics
///
/// Fails on duplicate jobs or an unexpected database operation.
fn resolve(scene: &mut Scene) -> anyhow::Result<()> {
    let (jobs, mut rx) = mpsc::channel(2);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    let Work::Explore(job) = rx.try_recv()? else {
        panic!("missing exploration")
    };
    job.run(&mut scene.db, &scene.definitions);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(rx.is_empty() && scene.hub.items.opening.is_empty());
    Ok(())
}

/// Two explorers share a single roll and the winner keeps the only item after reload.
///
/// # Errors
///
/// Propagates generation, transport, inventory and database errors.
///
/// # Panics
///
/// Fails on early disclosure, duplicate IDs, reroll or an unreleased view.
#[test]
fn stationary_automatic_loot() -> anyhow::Result<()> {
    let (mut scene, mut peer) = populated()?;
    assert!(
        profiles::register_station(&scene.db, 17, &["10605", "9964", "1", "1", "0", "32"]).is_err()
    );
    for id in [OWNER, PEER] {
        scene.hub.dispatch(id, OPEN)?;
        scene.hub.dispatch(id, OPEN)?;
    }
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    resolve(&mut scene)?;
    let loaded = profiles::discover(&mut scene.db, 17, target(WARDROBE), &scene.definitions)?;
    let [single] = loaded.contents.as_slice() else {
        panic!("incorrect roll")
    };
    let packet = Packet::Add {
        target: loaded.target,
        groups: vec![Group {
            item: single.item(),
            second: None,
        }],
    }
    .encode()?;
    for viewer in [&mut scene.viewer, &mut peer] {
        assert_eq!(drain(viewer, &mut transport()?)?, [(1, packet.clone())]);
    }
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [OWNER, PEER].map(|session| Notice::Applied(Event {
                session,
                action: Action::ContainerContents(WARDROBE)
            }))
        )
    });
    let claim = request(1, single.id(), Location::Stationary(WARDROBE), Root);
    scene.hub.dispatch(OWNER, &claim)?;
    assert!(scene.hub.dispatch(PEER, &claim).is_err());
    scene.commit()?;
    scene.hub.leave(OWNER);
    scene.hub.leave(PEER);
    assert!(scene.hub.items.stations.is_empty() && scene.hub.items.visits.is_empty());
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert!(profiles::stationary_containers(&scene.db, 17, &scene.definitions)?.is_empty());
    assert!(
        profiles::discover(&mut scene.db, 17, loaded.target, &scene.definitions)?
            .contents
            .is_empty()
    );
    assert!(scene.saved()?.get(single.id()).is_some());
    Ok(())
}

/// A failed insert leaves no flag or identity and retries are safe.
///
/// # Errors
///
/// Propagates setup, delivery and database errors.
///
/// # Panics
///
/// Fails on a leaked reservation, disclosure or incorrect outcome.
#[test]
fn stationary_automatic_rollback() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let counts = |db: &Connection| {
        db.query_row("SELECT (SELECT count(*) FROM temp.inventory_ids),(SELECT count(*) FROM stationary_containers)",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?)))
    };
    let before = counts(&scene.db)?;
    scene.db.execute_batch("CREATE TRIGGER broken BEFORE INSERT ON stationary_items BEGIN SELECT RAISE(ABORT,'write failure'); END;")?;
    scene.hub.dispatch(OWNER, OPEN)?;
    resolve(&mut scene)?;
    assert_eq!(counts(&scene.db)?, before);
    assert!(scene.hub.items.stations.is_empty());
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [Notice::Rejected(Event {
                session: OWNER,
                action: Action::ContainerContents(WARDROBE)
            })]
        )
    });
    scene.db.execute_batch("DROP TRIGGER broken;")?;
    scene.hub.dispatch(OWNER, OPEN)?;
    resolve(&mut scene)?;
    assert_eq!(counts(&scene.db)?, (before.0 + 1, 1));
    assert!(profiles::discover(&mut scene.db, 18, target(WARDROBE), &scene.definitions).is_err());
    Ok(())
}

/// Policy, forged slots, lost range and stale generations cannot authorize views.
///
/// # Errors
///
/// Propagates setup, request and worker errors.
///
/// # Panics
///
/// Fails if a denied or stale actor receives ownership or contents.
#[test]
fn stationary_automatic_authority() -> anyhow::Result<()> {
    let (mut scene, mut peer) = populated()?;
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |event, _| {
            if event.session == PEER {
                Decision::Cancel
            } else {
                Decision::Allow
            }
        });
    let mut fake = OPEN.to_vec();
    fake[18] = 1;
    assert!(scene.hub.dispatch(OWNER, &fake).is_err());
    scene.hub.dispatch(PEER, OPEN)?;
    assert!(scene.hub.items.opening.is_empty());
    scene.hub.dispatch(OWNER, OPEN)?;
    let (jobs, mut rx) = mpsc::channel(1);
    let hold = jobs.try_reserve().unwrap();
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    scene.hub.members.get_mut(&OWNER).unwrap().position[2] = 0.0;
    drop(hold);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(rx.is_empty() && scene.hub.items.opening.is_empty());
    scene.hub.members.get_mut(&OWNER).unwrap().position[2] = 1.0;
    scene.hub.dispatch(OWNER, OPEN)?;
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    let Work::Explore(job) = rx.try_recv()? else {
        panic!("missing exploration")
    };
    scene.hub.leave(OWNER);
    job.run(&mut scene.db, &scene.definitions);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(scene.hub.items.stations.is_empty() && scene.hub.items.opening.is_empty());
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.iter()
                .filter(|n| matches!(
                    n,
                    Notice::Cancelled(Event {
                        action: Action::ContainerContents(_),
                        ..
                    })
                ))
                .count(),
            2
        )
    });
    Ok(())
}

/// Every reachable weighted item can be written and reloaded by this server.
///
/// # Errors
///
/// Propagates dictionary and storage codec errors.
///
/// # Panics
///
/// Fails on a missing or misidentified production item.
#[test]
fn stationary_automatic_dictionary() -> anyhow::Result<()> {
    let (names, definitions) = crate::wardrobe::dictionary()?;
    let mut found = HashSet::new();
    for code in 1..=11 {
        let profile = world::loot::Profile::try_from(code).unwrap();
        for seed in 0..1024 {
            for kind in world::loot::roll(seed, [10605, 9964, 1], 1, 0, profile, 32) {
                if found.insert(kind) {
                    let item = Clothing::loot(ItemId(100), kind, &definitions)?;
                    let saved = Clothing::from_record(item.record(), &definitions)?;
                    assert_eq!(item.record(), saved.record());
                }
            }
        }
    }
    assert_eq!(
        names
            .iter()
            .filter(|name| !found.contains(name.as_str()))
            .collect::<Vec<_>>(),
        Vec::<&String>::new()
    );
    Ok(())
}

/// More explored slots than the local registration limit survive startup.
///
/// # Errors
///
/// Propagates initialization, discovery, restart and decoding failures.
///
/// # Panics
///
/// Fails on duplicate identities, eager map loading or a changed saved roll.
#[test]
fn stationary_automatic_scale() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let mut rolled = Vec::new();
    let mut ids = HashSet::new();
    let records = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../world/data/storage.bin"
    ));
    for &[a, b, c, d, z, object, index, _, _] in records.as_chunks::<9>().0.iter().take(1024) {
        let square = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let address = Container::Object {
            square,
            object: object.into(),
            index: index.into(),
        };
        let state = profiles::discover(&mut scene.db, 17, address, &scene.definitions)?;
        let items = state.contents.iter().map(Clothing::id).collect::<Vec<_>>();
        assert!(items.iter().all(|id| ids.insert(*id)));
        rolled.push((address, items));
    }
    assert_eq!(rolled.len(), 1024);
    assert!(rolled.iter().any(|(_, items)| items.is_empty()) && !ids.is_empty());
    profiles::register_station(&scene.db, 17, &["1200", "3400", "0", "2", "0", "8"])?;
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert_eq!(
        profiles::stationary_containers(&scene.db, 17, &scene.definitions)?.len(),
        1
    );
    for (address, items) in rolled {
        let loaded = profiles::discover(&mut scene.db, 17, address, &scene.definitions)?;
        assert!(loaded.contents.iter().map(Clothing::id).eq(items));
    }
    Ok(())
}

#[path = "cartons.rs"]
mod carton_tests;

/// Replays the V946 inventory request before the V948 movement report.
///
/// # Errors
///
/// Propagates fixture, packet, database and delivery errors.
///
/// # Panics
///
/// Fails on remote access, an extra roll, duplicate approval or a lost query.
#[test]
fn yard_interest() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let request = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/station-v946.bin"
    ));
    let key = StationKey {
        square: Square {
            x: 15443,
            y: 2907,
            z: 0,
        },
        object: 1,
        index: 0,
    };
    scene.hub.members.get_mut(&OWNER).unwrap().position = [15444.05, 2905.98, 0.0];
    scene.hub.dispatch(OWNER, request)?;
    scene.hub.dispatch(OWNER, request)?;
    assert!(scene.hub.items.opening.is_empty());
    assert!(scene.hub.items.stations.is_empty());
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    scene.hub.members.get_mut(&OWNER).unwrap().position = [15444.45, 2907.98, 0.0];
    scene
        .hub
        .visible_floor(OWNER, Some([15444.05, 2905.98, 0.0]));
    resolve(&mut scene)?;
    scene.hub.dispatch(OWNER, request)?;
    let replies = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(replies.len(), 1);
    assert!(
        matches!(Packet::decode(&replies[0].1,Source::Server)?,Packet::Add{target:t,..} if t==target(key))
    );
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [Notice::Applied(Event {
                session: OWNER,
                action: Action::ContainerContents(key)
            })]
        )
    });
    Ok(())
}

/// Ensures early interest cannot bypass reach, survive expiry or cross generations.
///
/// # Errors
///
/// Propagates an unexpected admission or valid query failure.
///
/// # Panics
///
/// Fails on authorization without a fresh, nearby and known target.
#[test]
fn approaching_wardrobe_is_not_a_permission() -> anyhow::Result<()> {
    let (mut scene, _peer) = populated()?;
    let hub = &mut scene.hub;
    hub.members.get_mut(&OWNER).unwrap().position[0] += 3.0;
    assert!(hub.dispatch(OWNER, OPEN).is_err());
    hub.members.get_mut(&OWNER).unwrap().position[0] -= 1.0;
    let mut forged = OPEN.to_vec();
    forged[18] = 7;
    assert!(hub.dispatch(OWNER, &forged).is_err());
    hub.dispatch(OWNER, OPEN)?;
    hub.members.get_mut(&OWNER).unwrap().position[0] -= 1.0;
    hub.approach(OWNER, Instant::now() + Duration::from_secs(2));
    assert!(hub.items.approaching.is_empty());
    assert!(hub.items.opening.is_empty());
    hub.members.get_mut(&OWNER).unwrap().position[0] += 1.0;
    hub.dispatch(OWNER, OPEN)?;
    hub.leave(OWNER);
    assert!(hub.items.approaching.is_empty());
    assert!(hub.items.opening.is_empty());
    assert!(hub.dispatch(OWNER, OPEN).is_err());
    Ok(())
}
