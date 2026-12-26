//! Two simple items through disclosure, policy, SQLite, observer delivery and restart.

use super::*;

/// Stock client deposit with a synthetic reference, item IDs and cupboard square.
const DEPOSIT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../protocol/tests/fixtures/equipment/station-pair.bin"
));

/// Stock client withdrawal after its successful cupboard deposit.
const WITHDRAW: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../protocol/tests/fixtures/equipment/station-pair-back.bin"
));

/// Builds an empty cupboard of `capacity` and an owner with two rags and a sheet.
///
/// # Errors
///
/// Propagates fixture, definition, storage or delivery errors.
///
/// # Panics
///
/// Requires a registered owner, private event registry and an empty disclosure.
fn supplied(capacity: &str) -> anyhow::Result<(Scene, Viewer)> {
    supplied_type(capacity, "RippedSheets")
}

/// Gives the owner two `kind` instances at a cupboard of `capacity`.
///
/// # Errors
///
/// Propagates fixture, definition, storage or delivery errors.
///
/// # Panics
///
/// Requires the original owner, private event registry and an empty disclosure.
fn supplied_type(capacity: &str, kind: &str) -> anyhow::Result<(Scene, Viewer)> {
    let mut scene = Scene::new()?;
    scene
        .definitions
        .clothing
        .insert("Comb".into(), (44, String::new(), String::new()));
    scene
        .definitions
        .register_plain("MagnesiumShavings", 2702, 1)?;
    scene
        .definitions
        .register_plain("RippedSheets", 3771, 100)?;
    scene.definitions.register_plain("Sheet", 3898, 1000)?;
    scene
        .definitions
        .register_plain("ShotgunShellsCarton", 4064, 15000)?;
    let mut inventory = scene.live().clone();
    inventory.insert(Clothing::loot(THIRD, "Sheet", &scene.definitions)?)?;
    for id in [FIRST, SECOND] {
        inventory.insert(Clothing::loot(id, kind, &scene.definitions)?)?;
    }
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1",
        [inventory.to_character()?],
    )?;
    scene.hub.members.get_mut(&OWNER).unwrap().inventory = Some((PlayerId(1), inventory));
    profiles::register_station(&scene.db, 17, &["1200", "3400", "0", "2", "0", capacity])?;
    let mut peer = second(&mut scene, PEER)?;
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    scene.hub.restore_stations(profiles::stationary_containers(
        &scene.db,
        17,
        &scene.definitions,
    )?)?;
    assert!(scene.hub.dispatch(OWNER, DEPOSIT).is_err());
    for (session, viewer) in [(OWNER, &mut scene.viewer), (PEER, &mut peer)] {
        scene.hub.dispatch(session, REQUEST)?;
        assert_eq!(
            drain(viewer, &mut transport()?)?,
            [(
                1,
                Packet::Add {
                    target: target(KEY),
                    groups: vec![]
                }
                .encode()?
            )]
        );
    }
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|notice| TIMELINE.with_borrow_mut(|v| v.push(notice)));
    Ok((scene, peer))
}

/// Verifies membership in both live state and cold storage after `deposited`.
///
/// # Errors
///
/// Propagates a failed inventory restoration or slot lookup for `scene`.
///
/// # Panics
///
/// Requires each original item in exactly one owner in its initial order.
fn verify(scene: &Scene, deposited: bool) -> anyhow::Result<()> {
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    let slots = profiles::stationary_containers(&scene.db, 17, &scene.definitions)?;
    let live_slot = &scene.hub.items.stations[&KEY].state;
    for contents in [&slots[0].contents, &live_slot.contents] {
        let ids = contents.iter().map(Clothing::id).collect::<Vec<_>>();
        assert_eq!(
            ids,
            if deposited {
                vec![FIRST, SECOND]
            } else {
                vec![]
            }
        );
    }
    let saved = scene.saved()?;
    assert_eq!(saved.to_character()?, scene.live().to_character()?);
    for id in [FIRST, SECOND] {
        assert_eq!(saved.get(id).is_none(), deposited);
    }
    Ok(())
}

/// Checks the entire approved set and rejects unsupported heavy items and containers.
///
/// # Errors
///
/// Propagates a missing dictionary key or invalid canonical item.
///
/// # Panics
///
/// Fails if any of the 553 approved types is lost or another family is admitted.
#[test]
fn station_pair_type_limits() -> anyhow::Result<()> {
    let registry = crate::test_registry::registry();
    let defs = &registry.definitions;
    let keys = defs
        .plain
        .keys()
        .iter()
        .map(String::as_str)
        .chain(character::HOUSEHOLD_ITEMS.iter().map(|(key, _)| *key));
    let mut count = 0;
    for kind in keys {
        let a = Clothing::loot(FIRST, kind, defs)?;
        let b = Clothing::loot(SECOND, kind, defs)?;
        assert!(a.plain_pair_weight_milli(&b).is_some());
        assert_eq!(a.plain_pair_weight_milli(&a), None);
        count += 1;
    }
    assert_eq!(count, 553);
    for kind in [
        "BenchAnvil",
        "BigTrunk1",
        "BlacksmithAnvil",
        "Axe",
        "WaterBottle",
    ] {
        assert!(Clothing::loot(FIRST, kind, defs).is_err());
    }
    for kind in ["Bag_Schoolbag", "Belt2"] {
        let a = Clothing::loot(FIRST, kind, defs)?;
        let b = Clothing::loot(SECOND, kind, defs)?;
        assert_eq!(a.plain_pair_weight_milli(&b), None);
    }
    let a = Clothing::carton(FIRST, 95248, defs)?;
    let b = Clothing::carton(SECOND, 95248, defs)?;
    assert_eq!(a.plain_pair_weight_milli(&b), None);
    Ok(())
}

/// Exercises both endpoints with a legacy item and the lightest and heaviest supplies.
///
/// # Errors
///
/// Propagates setup, delivery or transaction failures.
///
/// # Panics
///
/// Fails on an incorrect timing bound or a missing or substituted item.
#[test]
fn station_pair_weight_bounds() -> anyhow::Result<()> {
    for (kind, millis) in [
        ("MagnesiumShavings", 10),
        ("Comb", 200),
        ("ShotgunShellsCarton", 3000),
    ] {
        let (mut scene, _peer) = supplied_type("2", kind)?;
        for (request, deposit) in [(DEPOSIT, true), (WITHDRAW, false)] {
            scene.hub.dispatch(OWNER, request)?;
            let replies = drain(&mut scene.viewer, &mut transport()?)?;
            assert_eq!(replies.len(), 1);
            assert_eq!(
                StationPair::decode(&replies[0].1, Source::Server)?.phase,
                Phase::Accepted(millis)
            );
            scene.commit()?;
            verify(&scene, deposit)?;
            assert_eq!(drain(&mut scene.viewer, &mut transport()?)?.len(), 5);
        }
        for id in [FIRST, SECOND] {
            assert_eq!(
                scene
                    .live()
                    .get(id)
                    .unwrap()
                    .garment()
                    .kind
                    .strip_prefix("Base."),
                Some(kind)
            );
        }
    }
    Ok(())
}

/// Moves a captured pair both ways and checks per-entry, per-recipient delivery.
///
/// # Errors
///
/// Propagates setup, action, packet or transactional failures.
///
/// # Panics
///
/// Fails on split decisions, duplicate claims, early disclosure or private leaks.
#[test]
fn station_pair_round_trip() -> anyhow::Result<()> {
    let (mut scene, mut peer) = supplied("2")?;
    let policies = Arc::get_mut(&mut scene.hub.events).unwrap();
    policies.before(5, |_, edit| {
        let Edit::Duration(duration) = edit else {
            panic!("expected duration")
        };
        assert_eq!(**duration, Duration::from_millis(100));
        **duration = Duration::from_millis(120);
        Decision::Allow
    });
    let mut owner_wire = transport()?;
    let mut peer_wire = transport()?;
    let mut pair = StationPair::decode(DEPOSIT, Source::Client)?;
    for deposit in [true, false] {
        TIMELINE.with_borrow_mut(Vec::clear);
        let body = pair.encode()?;
        assert_eq!(body, if deposit { DEPOSIT } else { WITHDRAW });
        scene.hub.dispatch(OWNER, &body)?;
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
        assert!(
            scene
                .hub
                .dispatch(PEER, &request(8, SECOND, Location::Stationary(KEY), Root))
                .is_err()
        );
        verify(&scene, !deposit)?;
        assert!(drain(&mut peer, &mut peer_wire)?.is_empty());
        let actor = Actor::Online(ONLINE);
        let status = |phase| {
            StationPair {
                actor,
                phase,
                ..pair
            }
            .encode()
        };
        assert_eq!(
            drain(&mut scene.viewer, &mut owner_wire)?,
            [(1, status(Phase::Accepted(120))?)]
        );
        scene.commit()?;
        verify(&scene, deposit)?;
        let mut private = Vec::new();
        let mut public = Vec::new();
        let root = Container::Inventory(actor);
        let slot = target(KEY);
        let (source, destination) = if deposit { (root, slot) } else { (slot, root) };
        for id in [FIRST, SECOND] {
            let item = Clothing::loot(id, "RippedSheets", &scene.definitions)?;
            let removal = Packet::Remove {
                target: source,
                item: id,
            }
            .encode()?;
            let addition = Packet::Add {
                target: destination,
                groups: vec![Group {
                    item: item.item(),
                    second: None,
                }],
            }
            .encode()?;
            public.push((
                1,
                if deposit {
                    addition.clone()
                } else {
                    removal.clone()
                },
            ));
            private.extend([(1, removal), (1, addition)]);
        }
        private.push((1, status(Phase::Done(120))?));
        assert_eq!(drain(&mut scene.viewer, &mut owner_wire)?, private);
        assert_eq!(drain(&mut peer, &mut peer_wire)?, public);
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
        let event = Event {
            session: OWNER,
            action: Action::MovePair {
                items: [FIRST, SECOND],
                reference: pair.action,
                key: KEY,
                deposit,
            },
        };
        TIMELINE.with_borrow(|v| {
            assert_eq!(
                v.as_slice(),
                [
                    Notice::Started(event, Duration::from_millis(120)),
                    Notice::Applied(event)
                ]
            )
        });
        pair.action = ActionId(4);
        pair.deposit = false;
    }
    Ok(())
}

/// Rejects a partial fit, missing or mixed children, cancellation and lost reach.
///
/// # Errors
///
/// Propagates fixture, cancellation, packet or restoration failures.
///
/// # Panics
///
/// Fails on any partial ownership change, repeated decision or stale submission.
#[test]
fn station_pair_authority() -> anyhow::Result<()> {
    let (mut small, _) = supplied("1")?;
    assert!(small.hub.dispatch(OWNER, DEPOSIT).is_err());
    verify(&small, false)?;
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    let (mut scene, mut peer) = supplied("2")?;
    let mut pair = StationPair::decode(DEPOSIT, Source::Client)?;
    for invalid in [THIRD, scene.item, ItemId(704)] {
        pair.items[1] = invalid;
        assert!(scene.hub.dispatch(OWNER, &pair.encode()?).is_err());
    }
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    scene.hub.dispatch(OWNER, DEPOSIT)?;
    scene.hub.dispatch(OWNER, &reject_transfer(ActionId(3))?)?;
    assert!(scene.hub.items.pending.is_empty());
    assert!(scene.hub.dispatch(OWNER, DEPOSIT).is_err());
    let mut retry = DEPOSIT.to_vec();
    retry[3] = 4;
    scene.hub.dispatch(OWNER, &retry)?;
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] += 10.0;
    let (jobs, rx) = mpsc::channel(1);
    scene.expire(&jobs);
    assert!(rx.is_empty() && scene.hub.items.pending.is_empty());
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    verify(&scene, false)?;
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(),
        [Notice::Started(a,_),Notice::Cancelled(b),Notice::Started(c,_),Notice::Rejected(d)]
            if a == b && c == d && a != c))
    });
    Ok(())
}

/// Rejects loss of the second item before submission and a departed generation.
///
/// # Errors
///
/// Propagates setup, delivery or storage verification failures.
///
/// # Panics
///
/// Fails if the tick submits a stale proposal, mutates SQLite or discloses a child.
#[test]
fn station_pair_stale_owner() -> anyhow::Result<()> {
    let (mut scene, mut peer) = supplied("2")?;
    let previous = scene.saved()?.to_character()?;
    scene.hub.dispatch(OWNER, DEPOSIT)?;
    let member = scene.hub.members.get_mut(&OWNER).unwrap();
    member.inventory.as_mut().unwrap().1.take(SECOND)?;
    let (jobs, rx) = mpsc::channel(1);
    scene.expire(&jobs);
    assert!(rx.is_empty() && scene.hub.items.pending.is_empty());
    scene.hub.leave(OWNER);
    assert!(scene.hub.dispatch(OWNER, DEPOSIT).is_err());
    assert_eq!(scene.saved()?.to_character()?, previous);
    assert!(scene.hub.items.stations[&KEY].state.contents.is_empty());
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    Ok(())
}

/// Confirms a veto and an invalid duration consume one transaction each.
///
/// # Errors
///
/// Propagates setup, delivery or storage verification failures.
///
/// # Panics
///
/// Fails on an extra decision, partial ownership change or false acceptance.
#[test]
fn station_pair_policy() -> anyhow::Result<()> {
    let (mut scene, mut peer) = supplied("2")?;
    let policies = Arc::get_mut(&mut scene.hub.events).unwrap();
    policies.before(5, |event, edit| {
        let Action::MovePair { reference, .. } = event.action else {
            panic!("expected pair")
        };
        let Edit::Duration(duration) = edit else {
            panic!("expected duration")
        };
        if reference == ActionId(3) {
            return Decision::Cancel;
        }
        **duration = Duration::from_nanos(1);
        Decision::Allow
    });
    for reference in [3, 4] {
        let mut body = DEPOSIT.to_vec();
        body[3] = reference;
        scene.hub.dispatch(OWNER, &body)?;
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
        assert!(scene.hub.items.pending.is_empty());
        assert_eq!(
            drain(&mut scene.viewer, &mut transport()?)?,
            [(1, reject_transfer(ActionId(reference))?.to_vec())]
        );
    }
    verify(&scene, false)?;
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(),
        [Notice::Cancelled(a),Notice::Rejected(b)] if a != b))
    });
    Ok(())
}

/// Aborts the second SQLite write and requires rollback of both owners.
///
/// # Errors
///
/// Propagates setup, trigger creation, packet or restoration errors.
///
/// # Panics
///
/// Fails on an early addition, missing refusal or durable first write.
#[test]
fn station_pair_last_write_rollback() -> anyhow::Result<()> {
    let (mut scene, mut peer) = supplied("2")?;
    scene.db.execute_batch(
        "CREATE TRIGGER fail_second BEFORE INSERT ON stationary_items WHEN NEW.item_id=702
         BEGIN SELECT RAISE(ABORT,'second insert refused'); END;",
    )?;
    scene.hub.dispatch(OWNER, DEPOSIT)?;
    scene.commit()?;
    verify(&scene, false)?;
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    let delivered = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(delivered.len(), 2);
    assert_eq!(delivered[1], (1, reject_transfer(ActionId(3))?.to_vec()));
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(),
        [Notice::Started(a,_),Notice::Rejected(b)] if a == b))
    });
    Ok(())
}
