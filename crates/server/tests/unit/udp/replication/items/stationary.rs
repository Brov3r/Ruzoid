//! Registered object contents across admission, movement, contention and restart.

use super::*;

#[path = "pairs.rs"]
mod pairs;

/// Authoritative test slot at the sanitized N transfer location.
const KEY: StationKey = StationKey {
    square: TILE,
    object: 2,
    index: 0,
};
/// Confirmed second generation in the shared room.
const PEER: SessionId = SessionId(93);
/// Independent source-derived slot-zero contents request.
const REQUEST: &[u8] = &[
    0x86, 0, 134, 0, 0, 4, 0, 0, 4, 176, 0, 0, 13, 72, 0, 0, 2, 0, 0,
];

/// Returns the expected stationary endpoint for `key`.
pub(super) fn target(key: StationKey) -> Container {
    Container::Object {
        square: [key.square.x, key.square.y, i32::from(key.square.z)],
        object: key.object,
        index: key.index,
    }
}

/// Builds an initialized one-slot container and returns the owner and peer.
///
/// # Errors
///
/// Propagates fixture, storage, admission or snapshot errors.
///
/// # Panics
///
/// Fails if the fixture does not admit two distinct characters.
fn room() -> anyhow::Result<(Scene, Viewer)> {
    let mut scene = issued()?;
    profiles::register_station(
        &scene.db,
        17,
        &["1200", "3400", "0", "2", "0", "1", "Base.Bag_Schoolbag"],
    )?;
    let peer = second(&mut scene, PEER)?;
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    scene.hub.restore_stations(profiles::stationary_containers(
        &scene.db,
        17,
        &scene.definitions,
    )?)?;
    TIMELINE.with_borrow_mut(Vec::clear);
    Ok((scene, peer))
}

/// Discloses the configured item to both generations and returns its identity.
///
/// # Errors
///
/// Propagates lookup, encoding or delivery failures for `scene` and `peer`.
///
/// # Panics
///
/// Fails on duplicate reports, wrong endpoints or multiple policy outcomes.
fn disclose(scene: &mut Scene, peer: &mut Viewer) -> anyhow::Result<ItemId> {
    let slots = profiles::stationary_containers(&scene.db, 17, &scene.definitions)?;
    let item = &slots[0].contents[0];
    let expected = Packet::Add {
        target: target(KEY),
        groups: vec![Group {
            item: item.item(),
            second: None,
        }],
    }
    .encode()?;
    TIMELINE.with_borrow_mut(Vec::clear);
    for (session, viewer) in [(OWNER, &mut scene.viewer), (PEER, peer)] {
        scene.hub.dispatch(session, REQUEST)?;
        scene.hub.dispatch(session, REQUEST)?;
        assert_eq!(drain(viewer, &mut transport()?)?, [(1, expected.clone())]);
    }
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [OWNER, PEER].map(|session| Notice::Applied(Event {
                session,
                action: Action::ContainerContents(KEY)
            }))
        )
    });
    Ok(item.id())
}

/// Exercises the competition for a seeded item and proves durable depletion.
///
/// # Errors
///
/// Propagates storage, fixture, request and transport errors.
///
/// # Panics
///
/// Fails on a stale generation, remote claim, duplicate item or private disclosure.
#[test]
fn stationary_contested_seed() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let corpse = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/request-body.bin"
    ));
    assert!(scene.hub.dispatch(OWNER, corpse).is_err());
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    let endpoint = Location::Stationary(KEY);
    let seed =
        profiles::stationary_containers(&scene.db, 17, &scene.definitions)?[0].contents[0].id();
    let claim = request(7, seed, endpoint, Root);
    assert!(scene.hub.dispatch(OWNER, &claim).is_err());
    let mut wrong = REQUEST.to_vec();
    wrong[18] = 1;
    assert!(scene.hub.dispatch(OWNER, &wrong).is_err());
    scene.hub.members.get_mut(&OWNER).unwrap().position[2] += 1.0;
    assert!(scene.hub.dispatch(OWNER, REQUEST).is_err());
    scene.hub.members.get_mut(&OWNER).unwrap().position = POSITION;
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    assert_eq!(disclose(&mut scene, &mut peer)?, seed);
    assert!(
        scene
            .hub
            .dispatch(OWNER, &request(6, FIRST, Root, endpoint))
            .is_err()
    );
    assert!(
        scene
            .hub
            .dispatch(OWNER, &request(6, FIRST, Root, Floor(TILE)))
            .is_err()
    );
    scene.hub.dispatch(OWNER, &claim)?;
    assert!(scene.hub.dispatch(PEER, &claim).is_err());
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    scene.commit()?;
    assert!(scene.hub.dispatch(OWNER, &claim).is_err());
    assert!(scene.hub.dispatch(PEER, &claim).is_err());
    assert_eq!(
        drain(&mut peer, &mut transport()?)?,
        [(
            1,
            Packet::Remove {
                target: target(KEY),
                item: seed
            }
            .encode()?
        )]
    );
    let packets = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(
        packets
            .iter()
            .map(|(ch, b)| (*ch, b[2]))
            .collect::<Vec<_>>(),
        [(1, 120), (1, 126), (1, 125), (1, 120)]
    );
    assert!(scene.saved()?.get(seed).unwrap().is_bag());
    scene.hub.leave(OWNER);
    assert!(scene.hub.dispatch(OWNER, REQUEST).is_err());
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    let slots = profiles::stationary_containers(&scene.db, 17, &scene.definitions)?;
    assert!(slots[0].contents.is_empty());
    let mut fresh = Hub::default();
    fresh.restore_stations(slots)?;
    let inventory = scene.saved()?;
    let (mut actor, mut viewer) = Presence::pair(ONLINE, "Owner", 13, inventory.appearance()?, 16);
    actor.inventory = Some((PlayerId(1), inventory));
    let rejoined = SessionId(104);
    fresh.enter(rejoined, POSITION, actor);
    assert!(
        fresh
            .dispatch(rejoined, &request(8, seed, Root, endpoint))
            .is_err()
    );
    fresh.dispatch(rejoined, REQUEST)?;
    assert_eq!(
        drain(&mut viewer, &mut transport()?)?,
        [(
            1,
            Packet::Add {
                target: target(KEY),
                groups: vec![]
            }
            .encode()?
        )]
    );
    Ok(())
}

/// Rechecks reach before submission and releases the square on departure.
///
/// # Errors
///
/// Propagates fixture, request, database and delivery errors.
///
/// # Panics
///
/// Fails on a distant or stale commit, leaked updates or an abandoned reservation.
#[test]
fn stationary_range_and_departure() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let seed = disclose(&mut scene, &mut peer)?;
    let endpoint = Location::Stationary(KEY);
    let claim = request(1, seed, endpoint, Root);
    scene.hub.dispatch(OWNER, &claim)?;
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] += 3.0;
    let (jobs, mut rx) = mpsc::channel(1);
    scene.expire(&jobs);
    assert!(rx.try_recv().is_err());
    assert!(scene.hub.items.pending.is_empty());
    let replies = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[1].1, reject_transfer(ActionId(1))?);
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    scene.hub.members.get_mut(&OWNER).unwrap().position = POSITION;
    scene
        .hub
        .dispatch(OWNER, &request(2, seed, endpoint, Root))?;
    scene.hub.leave(OWNER);
    scene.hub.dispatch(PEER, &claim)?;
    complete(&mut scene, PEER)?;
    assert!(scene.saved()?.get(seed).is_none());
    assert!(
        scene.hub.members[&PEER]
            .inventory
            .as_ref()
            .unwrap()
            .1
            .get(seed)
            .is_some()
    );
    assert!(
        profiles::stationary_containers(&scene.db, 17, &scene.definitions)?[0]
            .contents
            .is_empty()
    );
    Ok(())
}

/// Returns missed changes once and rolls back an interrupted deposit.
///
/// # Errors
///
/// Propagates fixture, transaction and delivery errors.
///
/// # Panics
///
/// Fails on a stale view, reordered updates, remote disclosure or lost ownership.
#[test]
fn stationary_resync_and_rollback() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let seed = disclose(&mut scene, &mut peer)?;
    let endpoint = Location::Stationary(KEY);
    scene.hub.members.get_mut(&PEER).unwrap().position[0] += 20.0;
    perform(&mut scene, 7, seed, endpoint, Root, 1000)?;
    perform(&mut scene, 8, FIRST, Root, endpoint, 1000)?;
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    scene.hub.members.get_mut(&PEER).unwrap().position = POSITION;
    scene.hub.revisit_stations(PEER);
    scene.hub.revisit_stations(PEER);
    let (jobs, _rx) = mpsc::channel(1);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    let updates = drain(&mut peer, &mut transport()?)?;
    assert_eq!(
        updates
            .iter()
            .map(|(ch, b)| (*ch, b[2]))
            .collect::<Vec<_>>(),
        [(1, 126), (1, 125)]
    );
    perform(&mut scene, 9, FIRST, endpoint, Root, 1000)?;
    assert_eq!(drain(&mut peer, &mut transport()?)?.len(), 1);
    scene.db.execute_batch(
        "CREATE TRIGGER forbid_station BEFORE INSERT ON stationary_items
        BEGIN SELECT RAISE(ABORT,'injected failure'); END;",
    )?;
    let worn = scene.live().worn_items().next().unwrap().id();
    let attempt = request(10, worn, Root, endpoint);
    scene.hub.dispatch(OWNER, &attempt)?;
    scene.commit()?;
    let result = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(result.len(), 2);
    assert_eq!(result[1].1, reject_transfer(ActionId(10))?);
    assert!(scene.saved()?.worn(worn));
    assert!(
        profiles::stationary_containers(&scene.db, 17, &scene.definitions)?[0]
            .contents
            .is_empty()
    );
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    Ok(())
}

/// Cancels disclosure before subscription and denies subsequent move attempts.
///
/// # Errors
///
/// Propagates setup and delivery failures.
///
/// # Panics
///
/// Fails if a denied or rate-limited viewer receives state or acquires access.
#[test]
fn stationary_veto_and_rate_limit() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |event, _| {
            if event.session == PEER && matches!(event.action, Action::ContainerContents(_)) {
                Decision::Cancel
            } else {
                Decision::Allow
            }
        });
    for _ in 0..8 {
        scene.hub.dispatch(PEER, REQUEST)?;
    }
    assert!(scene.hub.dispatch(PEER, REQUEST).is_err());
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [Notice::Cancelled(Event {
                session: PEER,
                action: Action::ContainerContents(KEY)
            }); 8]
        )
    });
    let seed =
        profiles::stationary_containers(&scene.db, 17, &scene.definitions)?[0].contents[0].id();
    let claim = request(1, seed, Location::Stationary(KEY), Root);
    assert!(scene.hub.dispatch(PEER, &claim).is_err());
    scene.hub.dispatch(OWNER, REQUEST)?;
    scene.hub.dispatch(OWNER, &claim)?;
    scene.commit()?;
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    Ok(())
}

#[path = "discovery.rs"]
mod discovery;

/// Direct bag and stationary moves use exactly one transaction per drag.
///
/// # Errors
///
/// Propagates fixture, request, database or transport errors.
///
/// # Panics
///
/// Fails on unverified parentage, a duplicated instance or a missing peer update.
#[test]
fn direct_station_bag() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let seed = disclose(&mut scene, &mut peer)?;
    let slot = Location::Stationary(KEY);
    perform(&mut scene, 1, seed, slot, Root, 1000)?;
    let id = scene.item;
    perform(&mut scene, 2, id, Root, Bag(FIRST), 288)?;
    assert!(
        scene
            .hub
            .dispatch(OWNER, &request(3, id, Bag(SECOND), slot))
            .is_err()
    );
    perform(&mut scene, 4, id, Bag(FIRST), slot, 1000)?;
    assert!(!scene.saved()?.ids().any(|i| i == id));
    perform(&mut scene, 5, id, slot, Bag(SECOND), 1000)?;
    let saved = scene.saved()?;
    assert!(saved.in_bag(SECOND, id).is_some());
    assert_eq!(saved.ids().filter(|i| *i == id).count(), 1);
    let updates = drain(&mut peer, &mut transport()?)?;
    assert_eq!(
        updates.iter().map(|(_, b)| b[2]).collect::<Vec<_>>(),
        [126, 125, 126]
    );
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    Ok(())
}

/// A loose instance can move directly into an authorized stationary slot.
///
/// # Errors
///
/// Propagates fixture, request, database or transport errors.
///
/// # Panics
///
/// Fails if the actor gains an item, the source survives or a duplicate succeeds.
#[test]
fn direct_station_floor() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let seed = disclose(&mut scene, &mut peer)?;
    let slot = Location::Stationary(KEY);
    let floor = Floor(Square { y: 3401, ..TILE });
    perform(&mut scene, 1, seed, slot, Root, 1000)?;
    scene.hub.dispatch(OWNER, &request(2, seed, Root, floor))?;
    scene.commit()?;
    let dropped = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(
        dropped.iter().map(|(_, b)| b[2]).collect::<Vec<_>>(),
        [120, 126, 129, 120]
    );
    let saved = scene.saved()?.to_character()?;
    perform(&mut scene, 3, seed, floor, slot, 1000)?;
    assert_eq!(scene.saved()?.to_character()?, saved);
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    assert!(
        scene
            .hub
            .dispatch(OWNER, &request(4, seed, floor, slot))
            .is_err()
    );
    let updates = drain(&mut peer, &mut transport()?)?;
    assert_eq!(
        updates.iter().map(|(_, b)| b[2]).collect::<Vec<_>>(),
        [126, 129, 132, 125]
    );
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    Ok(())
}

/// Compound transfers reserve both tiles and roll back every affected owner.
///
/// # Errors
///
/// Propagates fixture, request, database and delivery errors.
///
/// # Panics
///
/// Fails on acceptance of a race, a replayed cancellation, a distant source,
/// an updated character, an observer leak or a missing original placement.
#[test]
fn direct_station_conflicts() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let seed = disclose(&mut scene, &mut peer)?;
    let slot = Location::Stationary(KEY);
    let floor = Floor(Square { y: 3401, ..TILE });
    perform(&mut scene, 1, seed, slot, Root, 1000)?;
    scene.hub.dispatch(OWNER, &request(2, seed, Root, floor))?;
    scene.commit()?;
    drain(&mut scene.viewer, &mut transport()?)?;
    drain(&mut peer, &mut transport()?)?;
    let original = profiles::floor_drops(&scene.db, 17)?[0].body.clone();
    let transfer = |id| request(id, seed, floor, slot);
    scene.hub.dispatch(OWNER, &transfer(3))?;
    assert!(
        scene
            .hub
            .dispatch(PEER, &request(1, seed, floor, Root))
            .is_err()
    );
    scene.hub.dispatch(OWNER, &reject_transfer(ActionId(3))?)?;
    assert!(scene.hub.dispatch(OWNER, &transfer(3)).is_err());
    drain(&mut scene.viewer, &mut transport()?)?;
    scene.hub.dispatch(OWNER, &transfer(4))?;
    // The slot remains in reach but the loose source does not.
    scene.hub.members.get_mut(&OWNER).unwrap().position[1] -= 1.0;
    let (jobs, mut rx) = mpsc::channel(1);
    scene.expire(&jobs);
    assert!(rx.try_recv().is_err());
    let refused = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(refused[1].1, reject_transfer(ActionId(4))?);
    scene.hub.members.get_mut(&OWNER).unwrap().position = POSITION;
    scene.db.execute_batch(
        "CREATE TRIGGER forbid_station BEFORE INSERT ON stationary_items
        BEGIN SELECT RAISE(ABORT,'injected failure'); END;",
    )?;
    scene.hub.dispatch(OWNER, &transfer(5))?;
    scene.commit()?;
    let refused = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(refused.len(), 2);
    assert_eq!(refused[1].1, reject_transfer(ActionId(5))?);
    assert!(scene.hub.dispatch(OWNER, &transfer(5)).is_err());
    assert_eq!(profiles::floor_drops(&scene.db, 17)?[0].body, original);
    assert!(
        profiles::stationary_containers(&scene.db, 17, &scene.definitions)?[0]
            .contents
            .is_empty()
    );
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    assert!(scene.saved()?.get(seed).is_none());
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    Ok(())
}

/// Direct map moves reserve both endpoints and publish only to authorized peers.
///
/// # Errors
///
/// Propagates fixture, request, database or transport errors.
///
/// # Panics
///
/// Fails on an unauthorized view, lost identity, replay, leaked peer update,
/// a partial commit or any change to the owner's character.
#[test]
fn direct_station_world() -> anyhow::Result<()> {
    let (mut scene, mut peer) = room()?;
    let seed = disclose(&mut scene, &mut peer)?;
    let saved = scene.saved()?.to_character()?;
    profiles::register_station(&scene.db, 17, &["1201", "3400", "0", "2", "0", "1"])?;
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    let source = Location::Stationary(KEY);
    let dest_key = StationKey {
        square: Square { x: 1201, ..TILE },
        ..KEY
    };
    let dest = Location::Stationary(dest_key);
    scene.hub.restore_stations(
        profiles::stationary_containers(&scene.db, 17, &scene.definitions)?
            .into_iter()
            .filter(|s| s.target == target(dest_key))
            .collect(),
    )?;
    let body = request(2, seed, source, dest);
    assert!(scene.hub.dispatch(OWNER, &body).is_err());
    let mut discover = REQUEST.to_vec();
    discover[9] += 1;
    scene.hub.dispatch(OWNER, &discover)?;
    drain(&mut scene.viewer, &mut transport()?)?;
    scene.hub.dispatch(OWNER, &body)?;
    assert!(
        scene
            .hub
            .dispatch(PEER, &request(1, seed, source, Root))
            .is_err()
    );
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] -= 1.0;
    let (jobs, mut rx) = mpsc::channel(1);
    scene.expire(&jobs);
    assert!(rx.try_recv().is_err());
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?[1].1,
        reject_transfer(ActionId(2))?
    );
    scene.hub.members.get_mut(&OWNER).unwrap().position = POSITION;
    scene.db.execute_batch(
        "CREATE TRIGGER forbid_station BEFORE INSERT ON stationary_items WHEN NEW.x=1201
        BEGIN SELECT RAISE(ABORT,'injected failure'); END;",
    )?;
    scene.hub.dispatch(OWNER, &request(3, seed, source, dest))?;
    scene.commit()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?[1].1,
        reject_transfer(ActionId(3))?
    );
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    scene.db.execute_batch("DROP TRIGGER forbid_station")?;
    perform(&mut scene, 4, seed, source, dest, 1000)?;
    assert!(
        scene
            .hub
            .dispatch(OWNER, &request(5, seed, source, dest))
            .is_err()
    );
    let updates = drain(&mut peer, &mut transport()?)?;
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].1[2], 126);
    let floor = Floor(Square { y: 3401, ..TILE });
    perform(&mut scene, 6, seed, dest, floor, 1000)?;
    assert_eq!(scene.saved()?.to_character()?, saved);
    assert!(
        profiles::stationary_containers(&scene.db, 17, &scene.definitions)?
            .iter()
            .all(|s| s.contents.is_empty())
    );
    assert_eq!(profiles::floor_drops(&scene.db, 17)?[0].item, seed);
    let updates = drain(&mut peer, &mut transport()?)?;
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].1[2], 129);
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    Ok(())
}
