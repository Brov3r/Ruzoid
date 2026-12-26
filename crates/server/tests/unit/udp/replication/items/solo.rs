//! Replay a continuous stock-client scenario with one owner and one database.

use super::*;
use crate::udp::replication::windows::Changes;
use craft_tests::{INPUT, supplied};

/// Resolves an equipment fixture from the protocol crate at compile time.
macro_rules! recording {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../protocol/tests/fixtures/equipment/",
            $name,
            ".bin"
        ))
        .to_vec()
    };
}

/// Tears the owned polo in `scene` and transfers two of its outputs in both directions.
///
/// Returns the instance to use for first aid and the total inventory count.
///
/// # Errors
///
/// Propagates fixture, transaction, catalog or inventory recovery errors.
///
/// # Panics
///
/// Fails on a missing output, incorrect group, inconsistent ownership or missing reply.
fn supplies(scene: &mut Scene) -> anyhow::Result<(ItemId, usize)> {
    let defs = &crate::test_registry::registry().definitions;
    profiles::register_station(&scene.db, 17, &["1200", "3400", "0", "2", "0", "2"])?;
    // The startup scan initializes manual slots and reserves the character's items.
    profiles::restore_inventory(&scene.db, 17, defs)?;
    scene
        .hub
        .restore_stations(profiles::stationary_containers(&scene.db, 17, defs)?)?;
    let mut release = recording!("unequip");
    release[3] = 15;
    release[43..45].copy_from_slice(&4_i16.to_be_bytes());
    release[57..61].copy_from_slice(&INPUT.0.to_be_bytes());
    for body in [release, recording!("rip-cotton")] {
        scene.hub.dispatch(OWNER, &body)?;
        scene.commit()?;
    }
    // Verify the reliable history delta before checking the cupboard's ordered replies.
    let crafted = craft_tests::completion(scene, &mut transport()?, "RipClothing")?;
    let order = crafted
        .iter()
        .map(|(channel, body)| (*channel, body[2]))
        .collect::<Vec<_>>();
    assert!(order.ends_with(&[(1, 125), (1, 126), (1, 122)]));
    let ids = scene
        .live()
        .items()
        .iter()
        .filter(|item| item.garment().kind == "Base.RippedSheets")
        .map(Clothing::id)
        .collect::<Vec<_>>();
    assert!((2..=5).contains(&ids.len()));
    let pair = [ids[0], ids[1]];
    let count = scene.live().items().len();
    // The test cupboard is at the same sanitized square as the transfer fixtures.
    scene.hub.dispatch(
        OWNER,
        &[
            0x86, 0, 134, 0, 0, 4, 0, 0, 4, 176, 0, 0, 13, 72, 0, 0, 2, 0, 0,
        ],
    )?;
    // Each batch uses a fresh receiver because this harness does not send RakNet ACKs.
    assert!(!drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    for sample in [recording!("station-pair"), recording!("station-pair-back")] {
        let mut transfer = StationPair::decode(&sample, Source::Client)?;
        transfer.items = pair;
        scene.hub.dispatch(OWNER, &transfer.encode()?)?;
        scene.commit()?;
        let slots = profiles::stationary_containers(&scene.db, 17, defs)?;
        let stored = slots[0]
            .contents
            .iter()
            .map(Clothing::id)
            .collect::<Vec<_>>();
        assert_eq!(
            stored,
            if transfer.deposit {
                pair.to_vec()
            } else {
                vec![]
            }
        );
        for id in pair {
            assert_eq!(scene.live().get(id).is_none(), transfer.deposit);
        }
        let replies = drain(&mut scene.viewer, &mut transport()?)?;
        assert_eq!(
            replies
                .iter()
                .map(|(channel, body)| (*channel, body[2]))
                .collect::<Vec<_>>(),
            [(1, 120), (1, 126), (1, 125), (1, 126), (1, 125), (1, 120)]
        );
    }
    Ok((pair[0], count))
}

/// Commits one timed strike in `scene` and finds the limb chosen by the server.
///
/// # Errors
///
/// Propagates a missing worker request, invalid save or failed map reload.
///
/// # Panics
///
/// Fails if the pane is not durable or there is no corresponding arm injury.
fn impact(scene: &mut Scene) -> anyhow::Result<u8> {
    crate::bootstrap::restore(&scene.db)?;
    scene.db.execute("UPDATE world_state SET seed=17", [])?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10774.5, 10270.5, 0.0];
    let mut request = recording!("window-smash");
    request[3] = 17;
    request[41..43].copy_from_slice(&4_i16.to_be_bytes());
    scene.hub.dispatch(OWNER, &request)?;
    let (jobs, mut queue) = mpsc::channel(1);
    std::thread::sleep(Duration::from_millis(710));
    scene.hub.settle_windows(&jobs, 17);
    let Work::Window(job) = queue.try_recv()? else {
        panic!("expected a window transaction")
    };
    job.run(&mut scene.db);
    scene.hub.settle_windows(&jobs, 17);
    assert!(!Changes::load(&scene.db, 17)?.is_empty());
    // Window updates use reliable delivery while health and action replies are ordered.
    let mut packets = Vec::new();
    scene
        .viewer
        .delivery
        .poll(&scene.viewer.tracks, &mut transport()?, &mut packets, 16)?;
    let mut kinds = Vec::new();
    let mut damage = Vec::new();
    let mut fragments = None;
    let mut next = 0;
    for datagram in packets {
        let Datagram::Data { records, .. } = Datagram::decode(&datagram)? else {
            panic!("expected window data")
        };
        for record in records {
            if let Some(part) = record.fragment {
                assert!(matches!(
                    record.delivery,
                    Delivery::Ordered {
                        order: Order {
                            channel: Channel(10),
                            ..
                        },
                        ..
                    }
                ));
                assert_eq!(
                    *fragments.get_or_insert((part.group, part.count)),
                    (part.group, part.count)
                );
                assert_eq!(next, part.index);
                next += 1;
                damage.extend_from_slice(record.body);
            } else {
                kinds.push(record.body[2]);
            }
        }
    }
    assert_eq!(next, fragments.unwrap().1);
    let snapshot = protocol::vitals::Snapshot::decode(&damage)?;
    assert_eq!(snapshot.player, OnlineId(4));
    let protocol::vitals::State::Damage(body) = snapshot.state else {
        panic!("expected owner damage")
    };
    assert_eq!(&body.parts, scene.live().body_parts());
    kinds.push(damage[2]);
    kinds.sort_unstable();
    assert_eq!(kinds, [89, 122, 122, 137, 167]);
    let saved = scene.saved()?;
    assert_eq!(saved.health(), scene.live().health());
    Ok(u8::try_from(
        saved
            .body_parts()
            .iter()
            .position(|p| p.conditions[0])
            .unwrap(),
    )?)
}

/// A rag held in the secondary hand does not prevent an exposed window strike.
///
/// # Errors
///
/// Propagates incompatible inventory, authority or transaction errors.
///
/// # Panics
///
/// Fails on an unnecessary refusal, a lost item or a missing injury.
#[test]
fn window_held_supply() -> anyhow::Result<()> {
    let mut scene = supplied("RippedSheets")?;
    let mut equip = recording!("hand-primary");
    equip[3] = 16;
    equip[61..65].copy_from_slice(&INPUT.0.to_be_bytes());
    equip[99] = 0;
    scene.hub.dispatch(OWNER, &equip)?;
    scene.commit()?;
    assert_eq!(scene.saved()?.hand_ids(), [None, Some(INPUT)]);
    assert!(!drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    let part = impact(&mut scene)?;
    let restored = scene.saved()?;
    assert_eq!(restored.hand_ids(), [None, Some(INPUT)]);
    assert!(restored.body_parts()[usize::from(part)].conditions[0]);
    Ok(())
}

/// A pending strike cannot overwrite a change to an otherwise eligible hand.
///
/// # Errors
///
/// Propagates fixture, request, inventory and queue errors.
///
/// # Panics
///
/// Fails if the tick submits the stale hit or retains its reservation.
#[test]
fn window_recheck_hand() -> anyhow::Result<()> {
    let mut scene = supplied("RippedSheets")?;
    scene.hub.members.get_mut(&OWNER).unwrap().position = [10774.5, 10270.5, 0.0];
    let mut request = recording!("window-smash");
    request[41..43].copy_from_slice(&4_i16.to_be_bytes());
    scene.hub.dispatch(OWNER, &request)?;
    let actor = scene.hub.members.get_mut(&OWNER).unwrap();
    actor
        .inventory
        .as_mut()
        .unwrap()
        .1
        .equip(INPUT, Hand::Secondary)?;
    let (jobs, queue) = mpsc::channel(1);
    scene.hub.settle_windows(&jobs, 17);
    assert!(queue.is_empty());
    assert!(!scene.hub.windows.timed(OWNER));
    assert_eq!(scene.live().hand_ids(), [None, Some(INPUT)]);
    assert_eq!(scene.saved()?.health(), [100.0; 17]);
    let replies = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(replies.len(), 2);
    assert_eq!(
        replies[1].1,
        reject_action(ActionId(request[3]), OnlineId(4))?
    );
    Ok(())
}

/// A dresser pickup can replace worn socks without dropping either instance.
///
/// # Errors
///
/// Propagates fixture setup, inventory, transport and transaction failures.
///
/// # Panics
///
/// Fails on an early displacement, stale layer, changed instance or replay.
#[test]
fn wear_occupied_socks() -> anyhow::Result<()> {
    let mut scene = supplied("Socks_Ankle")?;
    let old = scene
        .live()
        .worn_items()
        .find(|i| i.garment().location == "base:socks")
        .unwrap()
        .id();
    let mut request = wear(OnlineId(4), INPUT);
    let initial = scene.saved()?.to_character()?;
    scene.hub.dispatch(OWNER, &request)?;
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(request[3])).encode()?)?;
    assert_eq!(scene.saved()?.to_character()?, initial);
    assert_eq!(scene.live().to_character()?, initial);
    assert!(
        drain(&mut scene.viewer, &mut transport()?)?
            .iter()
            .all(|(_, body)| body[2] == 122)
    );
    request[3] += 1;
    scene.hub.dispatch(OWNER, &request)?;
    assert!(scene.live().worn(old));
    scene.commit()?;
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    let saved = scene.saved()?;
    assert!(!saved.worn(old) && saved.worn(INPUT));
    assert!(saved.get(old).is_some());
    let replies = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(
        replies
            .iter()
            .map(|(channel, b)| (*channel, b[2]))
            .collect::<Vec<_>>(),
        [(1, 122), (0, 17), (0, 18), (1, 122)]
    );
    assert_eq!(replies[1].1, saved.sync_clothing(OnlineId(4))?);
    assert_eq!(replies[2].1, saved.sync_visuals(OnlineId(4))?);
    // The second swap uses another instance of the same type as in the solo capture.
    let other = ItemId(707);
    let mut inventory = saved;
    inventory.insert(Clothing::loot(other, "Socks_Ankle", &scene.definitions)?)?;
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1",
        [inventory.to_character()?],
    )?;
    scene.hub.members.get_mut(&OWNER).unwrap().inventory = Some((PlayerId(1), inventory));
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    request[3] += 1;
    request[56..60].copy_from_slice(&other.0.to_be_bytes());
    scene.hub.dispatch(OWNER, &request)?;
    scene.commit()?;
    let swapped = scene.saved()?;
    assert!(swapped.worn(other) && !swapped.worn(INPUT));
    assert!(swapped.get(INPUT).is_some());
    assert_eq!(
        swapped
            .worn_items()
            .filter(|i| i.garment().location == "base:socks")
            .count(),
        1
    );
    Ok(())
}

/// Verifies that crafting, storage, injury and changing a dressing compose safely.
///
/// # Errors
///
/// Propagates fixture decoding, inventory admission, queue and SQLite failures.
///
/// # Panics
///
/// Fails on a stale item, duplicate award, lost dressing or partial database update.
#[test]
fn solo_replay() -> anyhow::Result<()> {
    let mut scene = supplied("Tshirt_PoloTINT")?;
    let (item, count) = supplies(&mut scene)?;
    let part = impact(&mut scene)?;
    let index = usize::from(part);
    let initial = scene.live().experience()?;
    let mut apply = recording!("apply-bandage");
    let mut remove = recording!("remove-bandage");
    for (body, offset) in [(&mut apply, 90), (&mut remove, 83)] {
        for pos in [42, 60, offset] {
            body[pos..pos + 2].copy_from_slice(&4_i16.to_be_bytes());
        }
        body[offset + 6] = part;
    }
    apply[3] = 18;
    apply[74..78].copy_from_slice(&item.0.to_be_bytes());
    scene.hub.dispatch(OWNER, &apply)?;
    scene.commit()?;
    let trained = scene.saved()?.experience()?;
    assert_ne!(initial, trained);
    let dressed = scene.live().ids().collect::<HashSet<_>>();
    assert!(!dressed.contains(&item));
    remove[3] = 19;
    scene.hub.dispatch(OWNER, &remove)?;
    scene.commit()?;
    let exposed = scene.saved()?;
    assert!(exposed.body_parts()[index].conditions[0]);
    assert_eq!(exposed.items().len(), count);
    let returned = exposed.ids().find(|id| !dressed.contains(id)).unwrap();
    apply[3] = 20;
    apply[74..78].copy_from_slice(&returned.0.to_be_bytes());
    scene.hub.dispatch(OWNER, &apply)?;
    scene.commit()?;
    let defs = &crate::test_registry::registry().definitions;
    profiles::restore_inventory(&scene.db, 17, defs)?;
    let restored = Inventory::from_character(&scene.saved()?.to_character()?, defs)?;
    assert_eq!(restored.experience()?, trained);
    assert!(restored.body_parts()[index].bandage.is_some());
    assert_eq!(restored.ids().collect::<HashSet<_>>(), dressed);
    assert!(
        profiles::stationary_containers(&scene.db, 17, defs)?[0]
            .contents
            .is_empty()
    );
    Ok(())
}
