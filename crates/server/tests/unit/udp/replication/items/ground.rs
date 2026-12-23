//! Ground containers through the ordered delivery and durable transaction paths.

use super::*;

/// Independent generation watching the owner's square.
const PEER: SessionId = SessionId(99);

/// First bag after the owner has placed it on the ground.
const PLACED: Location = Location::GroundBag {
    bag: FIRST,
    square: TILE,
};

/// Returns a committed empty ground bag, the owner's scene and the peer's viewer.
///
/// # Errors
///
/// Propagates fixture, transaction or delivery errors.
///
/// # Panics
///
/// Fails if the peer did not receive exactly one initial placement.
fn placed() -> anyhow::Result<(Scene, Viewer)> {
    let mut scene = issued()?;
    let mut peer = second(&mut scene, PEER)?;
    scene
        .hub
        .dispatch(OWNER, &request(1, FIRST, Root, Floor(TILE)))?;
    scene.commit()?;
    drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(
        drain(&mut peer, &mut transport()?)?,
        [(1, profiles::floor_drops(&scene.db, 17)?[0].body.clone())]
    );
    TIMELINE.with_borrow_mut(Vec::clear);
    Ok((scene, peer))
}

/// Moves a child to an independent peer and rejects conflicting or spoofed operations.
///
/// # Errors
///
/// Propagates dispatch, durability and transport errors.
///
/// # Panics
///
/// Fails on double ownership, private disclosure, duplicate decisions or stale placements.
#[test]
fn ground_bag_contested_transfer() -> anyhow::Result<()> {
    let (mut scene, mut peer) = placed()?;
    let item = scene.item;
    let record = scene.live().get(item).unwrap().record().to_vec();
    let body = request(2, item, Root, PLACED);
    let wrong = Location::GroundBag {
        bag: FIRST,
        square: Square {
            x: TILE.x + 1,
            ..TILE
        },
    };
    for endpoint in [
        wrong,
        Location::GroundBag {
            bag: SECOND,
            square: TILE,
        },
    ] {
        assert!(
            scene
                .hub
                .dispatch(OWNER, &request(2, item, Root, endpoint))
                .is_err()
        );
    }
    assert!(scene.hub.dispatch(PEER, &body).is_err());
    let mut forged = body.clone();
    forged[17] = 4;
    assert!(scene.hub.dispatch(OWNER, &forged).is_err());
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    scene.hub.dispatch(OWNER, &body)?;
    assert!(scene.hub.dispatch(PEER, &pickup(FIRST)).is_err());
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    let public =
        GroundBagTransfer::decode(&body)?.update(scene.live().get(item).unwrap().item())?;
    scene.commit()?;
    assert_eq!(drain(&mut peer, &mut transport()?)?, [(1, public)]);
    let private = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(
        private
            .iter()
            .map(|(ch, b)| (*ch, b[2]))
            .collect::<Vec<_>>(),
        [(1, 120), (1, 126), (1, 125), (1, 120)]
    );
    let event = movement(2, item, Root, PLACED);
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [
                Notice::Started(event, Duration::from_secs(1)),
                Notice::Applied(event)
            ]
        )
    });
    let restored = profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert_eq!(restored[0].1.ids().collect::<Vec<_>>(), [FIRST, item]);
    assert_eq!(
        restored[0].0.body,
        scene.hub.items.square(TILE).next().unwrap().row.body
    );
    let take = request(3, item, PLACED, Root);
    scene.hub.members.get_mut(&PEER).unwrap().position[0] += 2.0;
    assert!(scene.hub.dispatch(PEER, &take).is_err());
    scene.hub.members.get_mut(&PEER).unwrap().position = POSITION;
    scene.hub.dispatch(PEER, &take)?;
    assert!(scene.hub.dispatch(OWNER, &take).is_err());
    complete(&mut scene, PEER)?;
    assert!(scene.hub.dispatch(PEER, &take).is_err());
    assert!(scene.hub.dispatch(OWNER, &take).is_err());
    assert_eq!(
        scene.hub.members[&PEER]
            .inventory
            .as_ref()
            .unwrap()
            .1
            .get(item)
            .unwrap()
            .record(),
        record
    );
    assert!(scene.saved()?.get(item).is_none());
    let public = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(public.len(), 1);
    assert_eq!((public[0].0, public[0].1[2]), (1, 126));
    let restored = profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert_eq!(restored[0].1.ids().collect::<Vec<_>>(), [FIRST]);
    Ok(())
}

/// A failed floor write never releases a worn slot or updates a viewer.
///
/// # Errors
///
/// Propagates fixture, database, dispatch or transport errors.
///
/// # Panics
///
/// Fails on a false success, incomplete rollback or wrong terminal event.
#[test]
fn ground_bag_rollback() -> anyhow::Result<()> {
    let (mut scene, mut peer) = placed()?;
    let before = profiles::floor_drops(&scene.db, 17)?;
    let garment = scene.live().worn_items().next().unwrap().id();
    let body = request(2, garment, Root, PLACED);
    scene.db.execute_batch(
        "CREATE TRIGGER reject_update BEFORE UPDATE ON floor_drops
        BEGIN SELECT RAISE(ABORT,'injected failure'); END;",
    )?;
    scene.hub.dispatch(OWNER, &body)?;
    scene.commit()?;
    assert!(scene.saved()?.worn(garment));
    assert_eq!(
        profiles::floor_drops(&scene.db, 17)?[0].body,
        before[0].body
    );
    assert_eq!(
        scene.hub.items.square(TILE).next().unwrap().row.body,
        before[0].body
    );
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [
            (
                1,
                GroundBagTransfer::decode(&body)?.reply(ONLINE, Phase::Accepted(1000))?
            ),
            (1, reject_transfer(ActionId(2))?.to_vec())
        ]
    );
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| assert!(matches!(v.as_slice(), [Notice::Started(a,_),Notice::Rejected(b)] if a == b && matches!(a.action, Action::Move { unequip:true,.. }))));
    Ok(())
}

/// Checks net changes across visibility transitions and generation cleanup.
///
/// # Errors
///
/// Propagates fixture, transfer or transport errors.
///
/// # Panics
///
/// Fails if hidden moves leak, accumulate redundant updates or repeat a placement.
#[test]
fn ground_bag_returns_to_view() -> anyhow::Result<()> {
    let (mut scene, mut peer) = placed()?;
    let far = [2200.5, 3400.25, 0.0];
    scene.hub.members.get_mut(&PEER).unwrap().position = far;
    let item = scene.item;
    perform(&mut scene, 2, item, Root, PLACED, 1000)?;
    perform(&mut scene, 3, item, PLACED, Root, 1000)?;
    assert!(scene.hub.items.deferred.is_empty());
    perform(&mut scene, 4, item, Root, PLACED, 1000)?;
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    assert_eq!(scene.hub.items.deferred[&(FIRST, PEER)].len(), 1);
    scene.hub.members.get_mut(&PEER).unwrap().position = POSITION;
    scene.hub.visible_floor(PEER, Some(far));
    scene.hub.floor_for(PEER, &[[150, 425]]);
    let (jobs, _rx) = mpsc::channel(1);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    let updates = drain(&mut peer, &mut transport()?)?;
    assert_eq!(updates.len(), 1);
    assert_eq!((updates[0].0, updates[0].1[2]), (1, 125));
    assert!(scene.hub.items.deferred.is_empty());
    scene.hub.members.get_mut(&PEER).unwrap().position = far;
    perform(&mut scene, 5, item, PLACED, Root, 1000)?;
    assert_eq!(scene.hub.items.deferred.len(), 1);
    scene.hub.leave(PEER);
    assert!(scene.hub.items.deferred.is_empty());
    Ok(())
}

/// Checks that the last automatically loaded chunk also receives live insertions.
///
/// # Errors
///
/// Propagates fixture, transaction and delivery errors.
///
/// # Panics
///
/// Fails if a new placement is missing from an already loaded chunk.
#[test]
fn live_drop_at_chunk_edge() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let mut peer = second(&mut scene, PEER)?;
    let position = [1255.5, 3400.25, 0.0];
    scene.hub.members.get_mut(&PEER).unwrap().position = position;
    scene.hub.index.upsert(PEER, position, 13);
    scene
        .hub
        .dispatch(OWNER, &request(1, FIRST, Root, Floor(TILE)))?;
    scene.commit()?;
    let packets = drain(&mut peer, &mut transport()?)?;
    assert_eq!(packets.len(), 1);
    assert_eq!(packets[0].1[2], 129);
    Ok(())
}
