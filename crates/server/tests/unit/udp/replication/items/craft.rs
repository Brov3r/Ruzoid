//! One-input crafting through the live action owner and SQLite transaction.

use super::*;
use crate::events::Decision;
use request::request;

#[path = "../../../../../../protocol/tests/handcraft/request.rs"]
mod request;

/// Unique root input in this isolated test world.
pub(super) const INPUT: ItemId = ItemId(701);

/// Creates an admitted owner of `kind` and reserves all current identities.
///
/// # Errors
///
/// Propagates an incompatible catalog, character, world or database.
///
/// # Panics
///
/// Requires the fixture's owner and an unshared event registry.
pub(super) fn supplied(kind: &str) -> anyhow::Result<Scene> {
    let mut scene = Scene::new()?;
    let registry = crate::test_registry::registry();
    let definitions = &registry.definitions;
    scene.definitions = crate::wardrobe::world_dictionary()?.1;
    for (name, id, weight) in [
        ("AdhesiveBandageBox", 69, 1000),
        ("Bandaid", 371, 50),
        ("FishingHook", 1593, 50),
        ("FishingHookBox", 1594, 300),
        ("RippedSheets", 3771, 100),
        ("Sheet", 3898, 1000),
        ("SheetRope", 3902, 800),
        ("ShotgunShells", 4062, 60),
        ("ShotgunShellsBox", 4063, 1500),
        ("TongueDepressor", 4524, 100),
        ("TongueDepressorBox", 4525, 1000),
    ] {
        scene.definitions.register_plain(name, id, weight)?;
    }
    let mut request = CreatePlayer::decode(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/create-player.bin"
    )))?;
    request.worn.retain(|entry| entry.kind != kind);
    let save = character::initial(&request, POSITION, definitions)?;
    let mut inventory = Inventory::from_character(&save, definitions)?;
    inventory.insert(Clothing::loot(INPUT, kind, definitions)?)?;
    if inventory.can_wear(INPUT) {
        inventory.set_worn(INPUT, true)?;
    }
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1",
        [inventory.to_character()?],
    )?;
    scene.hub.members.get_mut(&OWNER).unwrap().inventory = Some((PlayerId(1), inventory));
    profiles::restore_inventory(&scene.db, 17, definitions)?;
    scene
        .hub
        .restore_cartons(world::furniture::Layout::default(), definitions.clone())?;
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|notice| TIMELINE.with_borrow_mut(|v| v.push(notice)));
    Ok(scene)
}

/// Requires one reliable history record for `key` and returns the ordered replies.
///
/// The test `scene` expires work after three seconds of active time. The
/// independent expected bytes include that time and one completed action.
///
/// # Errors
///
/// Propagates storage, `session` delivery and wire decoding failures.
///
/// # Panics
///
/// Fails on unknown, repeated, incomplete or uncommitted delivery.
pub(super) fn completion(
    scene: &mut Scene,
    session: &mut Session,
    key: &str,
) -> anyhow::Result<Vec<(u8, Vec<u8>)>> {
    let hours = 3.0_f64 * 16.0 / 3600.0;
    let mut expected = vec![0x86, 0, 28, 0, 4, 64, 0, 0, 0, 1];
    expected.extend(i16::try_from(key.len())?.to_be_bytes());
    expected.extend(key.as_bytes());
    expected.extend(1_i32.to_be_bytes());
    expected.extend(hours.to_be_bytes());
    let mut out = Vec::new();
    scene
        .viewer
        .delivery
        .poll(&scene.viewer.tracks, session, &mut out, 16)?;
    let mut ordered = Vec::new();
    let mut deltas = Vec::new();
    for datagram in out {
        let Datagram::Data { records, .. } = Datagram::decode(&datagram)? else {
            panic!("expected data")
        };
        for record in records {
            assert!(record.fragment.is_none());
            match record.delivery {
                Delivery::Ordered { order, .. } => {
                    ordered.push((order.channel.0, record.body.to_vec()))
                }
                Delivery::Reliable(_) => deltas.push(record.body.to_vec()),
                _ => panic!("unexpected craft delivery"),
            }
        }
    }
    let saved = scene.saved()?;
    assert_eq!(saved.hours_survived(), hours);
    assert_eq!(saved.sync_crafts(OnlineId(4))?, expected);
    assert_eq!(deltas, [expected]);
    Ok(ordered)
}

/// Validates each approved recipe, packet order, instance count and restored ownership.
///
/// # Errors
///
/// Propagates action, packet, delivery or transaction failures.
///
/// # Panics
///
/// Fails on an early mutation, stale input, lost identity, replay or duplicate result.
#[test]
fn craft_fixed_yields() -> anyhow::Result<()> {
    for (recipe, source, result, count, duration) in [
        ("Base.CraftSheetRope", "Sheet", "SheetRope", 1, 5000),
        ("Base.UntieSheetRope", "SheetRope", "Sheet", 1, 5000),
        (
            "Base.OpenBoxOfFishingHooks",
            "FishingHookBox",
            "FishingHook",
            10,
            500,
        ),
        (
            "Base.UnpackBoxOfAdhesiveBandages",
            "AdhesiveBandageBox",
            "Bandaid",
            24,
            5000,
        ),
        (
            "Base.UnpackTongueDepressors",
            "TongueDepressorBox",
            "TongueDepressor",
            20,
            500,
        ),
        (
            "Base.OpenBoxOfShotgunShells",
            "ShotgunShellsBox",
            "ShotgunShells",
            25,
            1500,
        ),
    ] {
        let mut scene = supplied(source)?;
        let mut session = transport()?;
        let body = request(1, recipe, INPUT.0);
        scene.hub.dispatch(OWNER, &body)?;
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
        assert!(scene.live().get(INPUT).is_some());
        let accept = Packet::TimedResult {
            action: ActionId(1),
            player: OnlineId(4),
            duration: Some(duration),
        };
        assert_eq!(
            drain(&mut scene.viewer, &mut session)?,
            [(1, accept.encode()?)]
        );
        scene.commit()?;
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
        let target = Container::Inventory(Actor::Online(OnlineId(4)));
        let packets = completion(
            &mut scene,
            &mut session,
            recipe.strip_prefix("Base.").unwrap(),
        )?;
        let [adds @ .., remove, done] = packets.as_slice() else {
            panic!("missing completion")
        };
        let mut ids = HashSet::new();
        let saved = scene.saved()?;
        for (channel, body) in adds {
            assert_eq!(*channel, 1);
            let Packet::Add {
                target: root,
                groups,
            } = Packet::decode(body, Source::Server)?
            else {
                panic!("expected addition")
            };
            assert_eq!(root, target);
            for group in groups {
                assert!(group.second.is_none() && ids.insert(group.item.id));
                let output = saved.get(group.item.id).unwrap();
                assert_eq!(output.garment().kind.strip_prefix("Base."), Some(result));
                assert_eq!(output.item().registry, group.item.registry);
            }
        }
        assert_eq!(ids.len(), count);
        assert_eq!(
            remove,
            &(
                1,
                Packet::Remove {
                    target,
                    item: INPUT
                }
                .encode()?
            )
        );
        assert_eq!(
            done,
            &(
                1,
                Packet::TimedResult {
                    action: ActionId(1),
                    player: OnlineId(4),
                    duration: None
                }
                .encode()?
            )
        );
        assert!(saved.get(INPUT).is_none());
        assert_eq!(saved.items().len(), count + 5);
        let reserved: i64 = scene.db.query_row(
            "SELECT count(*) FROM temp.inventory_ids WHERE reset_id=17 AND item_id=?1",
            [INPUT.0],
            |r| r.get(0),
        )?;
        assert_eq!(reserved, 0);
        profiles::restore_inventory(&scene.db, 17, &crate::test_registry::registry().definitions)?;
        TIMELINE.with_borrow(|v| assert!(matches!(v.as_slice(),
            [Notice::Started(a,_),Notice::Applied(b)] if a == b && matches!(a.action,Action::Craft {item:INPUT,..}))));
    }
    Ok(())
}

/// Replays solo frames 75 and 103 against an owned polo and the real catalog.
///
/// # Errors
///
/// Propagates setup, delivery, storage and save restoration failures.
///
/// # Panics
///
/// Fails if a worn garment can be torn, the released polo changes type,
/// an output exceeds coverage or the actor can repeat the craft.
#[test]
fn craft_captured_cotton() -> anyhow::Result<()> {
    let mut scene = supplied("Tshirt_PoloTINT")?;
    let mut session = transport()?;
    let body = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/rip-cotton.bin"
    ));
    let mut worn = *body;
    worn[3] = 14;
    assert!(scene.saved()?.worn(INPUT));
    scene.hub.dispatch(OWNER, &worn)?;
    assert_eq!(
        drain(&mut scene.viewer, &mut session)?,
        [(1, reject_action(ActionId(14), OnlineId(4))?.to_vec())]
    );
    // Frame 75 matches the existing 94-byte unequip fixture after substituting IDs.
    let mut release = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/unequip.bin"
    ))
    .to_vec();
    release[3] = 15;
    release[43..45].copy_from_slice(&4_i16.to_be_bytes());
    release[57..61].copy_from_slice(&INPUT.0.to_be_bytes());
    scene.hub.dispatch(OWNER, &release)?;
    scene.commit()?;
    assert!(!drain(&mut scene.viewer, &mut session)?.is_empty());
    let released = scene.saved()?;
    assert!(!released.worn(INPUT));
    assert_eq!(
        released.get(INPUT).unwrap().garment().kind,
        "Base.Tshirt_PoloTINT"
    );
    scene.hub.dispatch(OWNER, body)?;
    let accept = Packet::TimedResult {
        action: ActionId(16),
        player: OnlineId(4),
        duration: Some(4000),
    };
    assert_eq!(
        drain(&mut scene.viewer, &mut session)?,
        [(1, accept.encode()?)]
    );
    scene.commit()?;
    let packets = completion(&mut scene, &mut session, "RipClothing")?;
    assert_eq!(
        packets
            .iter()
            .map(|(ch, b)| (*ch, b[2]))
            .collect::<Vec<_>>(),
        [(1, 125), (1, 126), (1, 122)]
    );
    let saved = scene.saved()?;
    assert!(saved.get(INPUT).is_none());
    let count = saved
        .items()
        .iter()
        .filter(|item| item.garment().kind == "Base.RippedSheets")
        .count();
    assert!((2..=5).contains(&count));
    assert!(scene.hub.dispatch(OWNER, body).is_err());
    profiles::restore_inventory(&scene.db, 17, &crate::test_registry::registry().definitions)?;
    Ok(())
}

/// Applies ordered policy, invalid duration handling and both cancellation paths.
///
/// # Errors
///
/// Propagates fixture, request, transport and storage errors.
///
/// # Panics
///
/// Fails if a replay invokes policy twice or a cancelled input changes ownership.
#[test]
fn craft_policy_and_cancellation() -> anyhow::Result<()> {
    let mut scene = supplied("Sheet")?;
    let before = scene.saved()?.to_character()?;
    let events = Arc::get_mut(&mut scene.hub.events).unwrap();
    events.before(5, |event, edit| {
        let (Action::Craft { reference, .. }, Edit::Duration(duration)) = (event.action, edit)
        else {
            panic!("wrong event")
        };
        assert_eq!(**duration, Duration::from_secs(2));
        if reference == ActionId(1) {
            return Decision::Cancel;
        }
        **duration = if reference == ActionId(2) {
            Duration::from_nanos(10_000_001)
        } else {
            Duration::from_millis(450)
        };
        Decision::Allow
    });
    events.before(-5, |_, edit| {
        if let Edit::Duration(duration) = edit {
            **duration = Duration::from_secs(2);
        }
        Decision::Allow
    });
    for id in 1..=4 {
        let body = request(id, "Base.CraftSheetRope", INPUT.0);
        scene.hub.dispatch(OWNER, &body)?;
        if id < 3 {
            assert!(scene.hub.items.pending.is_empty());
        } else if id == 3 {
            scene
                .hub
                .dispatch(OWNER, &Packet::Cancel(ActionId(id)).encode()?)?;
        } else {
            scene.hub.leave(OWNER);
        }
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
    }
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(),
        [Notice::Cancelled(_), Notice::Rejected(_),
         Notice::Started(a,t), Notice::Cancelled(b), Notice::Started(c,_), Notice::Cancelled(d), Notice::Left(OWNER)]
        if a == b && c == d && *t == Duration::from_millis(450)))
    });
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(scene.saved()?.to_character()?, before);
    Ok(())
}

/// Exercises unsupported recipes, unavailable inputs and late output collisions.
///
/// # Errors
///
/// Propagates valid refusals, authorized requests or database errors.
///
/// # Panics
///
/// Fails on an unvalidated decision, partial reservation or false completion.
#[test]
fn craft_authority_and_rollback() -> anyhow::Result<()> {
    let mut scene = supplied("FishingHookBox")?;
    let recipe = "Base.OpenBoxOfFishingHooks";
    let before = scene.saved()?.to_character()?;
    let mut session = transport()?;
    for (id, name, input) in [
        (1, "Base.Unknown", INPUT),
        (2, "Base.CraftSheetRope", INPUT),
        (3, recipe, ItemId(900)),
    ] {
        scene.hub.dispatch(OWNER, &request(id, name, input.0))?;
        assert_eq!(
            drain(&mut scene.viewer, &mut session)?,
            [(1, reject_action(ActionId(id), OnlineId(4))?.to_vec())]
        );
    }
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    let body = request(4, recipe, INPUT.0);
    scene.hub.dispatch(OWNER, &body)?;
    assert_eq!(drain(&mut scene.viewer, &mut session)?.len(), 1);
    let collision = scene.hub.items.pending[&OWNER]
        .next
        .items()
        .last()
        .unwrap()
        .id();
    scene.db.execute(
        "INSERT INTO temp.inventory_ids(reset_id,item_id) VALUES(17,?1)",
        [collision.0],
    )?;
    scene.commit()?;
    assert!(scene.hub.dispatch(OWNER, &body).is_err());
    assert_eq!(
        drain(&mut scene.viewer, &mut session)?,
        [(1, reject_action(ActionId(4), OnlineId(4))?.to_vec())]
    );
    assert_eq!(scene.saved()?.to_character()?, before);
    let count: i64 = scene
        .db
        .query_row("SELECT count(*) FROM temp.inventory_ids", [], |r| r.get(0))?;
    assert_eq!(count, 7);
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(), [Notice::Started(a,_), Notice::Rejected(b)] if a == b))
    });
    Ok(())
}

/// A delayed commit survives departure without reverting a newer position.
///
/// # Errors
///
/// Propagates valid requests, reservations, checkpoint and reload failures.
///
/// # Panics
///
/// Fails if a saturated job stamps a history entry early, a stale departure
/// writes over a newer clock or the inventory transaction loses its output.
#[test]
fn craft_survives_departure() -> anyhow::Result<()> {
    let mut scene = supplied("Sheet")?;
    scene
        .hub
        .dispatch(OWNER, &request(1, "Base.CraftSheetRope", INPUT.0))?;
    let (jobs, mut rx) = mpsc::channel(1);
    let permit = jobs.try_reserve()?;
    scene.expire(&jobs);
    assert!(
        scene.hub.items.pending[&OWNER]
            .next
            .sync_crafts(OnlineId(4))
            .is_err()
    );
    drop(permit);
    scene.hub.settle(&jobs, 17, Duration::from_secs(9));
    let Work::Inventory(job) = rx.try_recv()? else {
        panic!("missing craft")
    };
    scene.hub.elapsed = Duration::from_secs(18);
    assert!(scene.hub.final_clock(PlayerId(2), OWNER).is_none());
    let clock = scene.hub.final_clock(PlayerId(1), OWNER).unwrap();
    scene.hub.leave(OWNER);
    assert!(scene.hub.final_clock(PlayerId(1), OWNER).is_none());
    job.run(&mut scene.db);
    let player = PlayerId(1);
    let position = [1201.5, 3400.25, 0.0];
    profiles::save_position(&scene.db, player, 17, position)?;
    let mut expected = scene.saved()?;
    assert!(expected.get(INPUT).is_none());
    assert_eq!(expected.hours_survived(), 0.04);
    let history = expected.sync_crafts(OnlineId(4))?;
    assert_eq!(
        &history[history.len() - 12..history.len() - 8],
        &1_i32.to_be_bytes()
    );
    let stale = profiles::Survival {
        hours: 0.03,
        definitions: clock.definitions.clone(),
    };
    clock.save(&scene.db, player, 17)?;
    assert!(stale.save(&scene.db, player, 17).is_err());
    let saved = scene.saved()?;
    expected.set_hours_survived(0.08)?;
    assert_eq!(saved.to_character()?, expected.to_character()?);
    assert_eq!(saved.sync_crafts(OnlineId(4))?, history);
    assert_eq!(
        &saved.to_character()?[10..22],
        position.map(f32::to_be_bytes).as_flattened()
    );
    Ok(())
}

/// Refuses held ingredients, over-capacity results and late loss of the input.
///
/// # Errors
///
/// Propagates valid refusal, inventory and delivery errors.
///
/// # Panics
///
/// Fails on an unauthorized decision, early resource changes or a stale write.
#[test]
fn craft_capacity_and_late_loss() -> anyhow::Result<()> {
    let mut scene = supplied("ShotgunShellsBox")?;
    let mut session = transport()?;
    let initial = scene.saved()?;
    let recipe = "Base.OpenBoxOfShotgunShells";
    for reference in 1..=2 {
        let mut inventory = initial.clone();
        if reference == 1 {
            inventory.equip(INPUT, Hand::Primary)?;
        } else {
            // Nine current instances minus the input plus 25 outputs exceed 32.
            for id in 900..903 {
                inventory.insert(Clothing::loot(ItemId(id), "Sheet", &scene.definitions)?)?;
            }
        }
        let before = inventory.to_character()?;
        scene.hub.members.get_mut(&OWNER).unwrap().inventory = Some((PlayerId(1), inventory));
        scene
            .hub
            .dispatch(OWNER, &request(reference, recipe, INPUT.0))?;
        assert_eq!(
            drain(&mut scene.viewer, &mut session)?,
            [(1, reject_action(ActionId(reference), OnlineId(4))?.to_vec())]
        );
        assert!(scene.hub.items.pending.is_empty());
        assert_eq!(scene.live().to_character()?, before);
    }
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    scene.hub.members.get_mut(&OWNER).unwrap().inventory = Some((PlayerId(1), initial.clone()));
    let body = request(3, recipe, INPUT.0);
    scene.hub.dispatch(OWNER, &body)?;
    assert_eq!(drain(&mut scene.viewer, &mut session)?.len(), 1);
    scene
        .hub
        .members
        .get_mut(&OWNER)
        .unwrap()
        .inventory
        .as_mut()
        .unwrap()
        .1
        .take(INPUT)?;
    let (jobs, rx) = mpsc::channel(1);
    scene.expire(&jobs);
    assert!(rx.is_empty() && scene.hub.items.pending.is_empty());
    assert_eq!(
        drain(&mut scene.viewer, &mut session)?,
        [(1, reject_action(ActionId(3), OnlineId(4))?.to_vec())]
    );
    assert!(scene.hub.dispatch(OWNER, &body).is_err());
    assert_eq!(scene.saved()?.to_character()?, initial.to_character()?);
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(), [Notice::Started(a,_), Notice::Rejected(b)] if a == b))
    });
    Ok(())
}

/// Applies the verified Tailoring bonus only to eligible clean garments.
///
/// # Errors
///
/// Propagates an incompatible perk, garment or character record.
///
/// # Panics
///
/// Fails if a plain or ineligible item can be ripped or coverage is exceeded.
#[test]
fn craft_tailoring_coverage() -> anyhow::Result<()> {
    let loaded = &crate::test_registry::registry().definitions;
    let (_, mut definitions) = crate::wardrobe::world_dictionary()?;
    let mut request = CreatePlayer::decode(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/create-player.bin"
    )))?;
    request.worn.clear();
    definitions
        .professions
        .get_mut(request.profession)
        .unwrap()
        .boosts
        .push(("Tailoring".to_owned(), 10));
    let bytes = character::initial(&request, POSITION, &definitions)?;
    let mut inventory = Inventory::from_character(&bytes, &definitions)?;
    for (key, expected) in [
        ("Tshirt_PoloTINT", Some(5)),
        ("Shirt_FormalTINT", Some(7)),
        ("Skirt_Mini", Some(3)),
        ("Socks_Long", None),
        ("Trousers_Denim", None),
        ("Sheet", None),
    ] {
        inventory.insert(Clothing::loot(INPUT, key, loaded)?)?;
        let selected = profiles::Recipe::plan("Base.RipClothing", &inventory, INPUT, loaded);
        assert_eq!(selected.map(|rule| rule.quantity), expected);
        inventory.take(INPUT)?;
    }
    Ok(())
}
