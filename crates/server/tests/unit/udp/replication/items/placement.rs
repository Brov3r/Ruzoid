//! Persistent ID 142 supply poses through pickup, trade and another floor insertion.

use super::{alarm_tests::received, *};

/// Separate account used for the durable exchange and subsequent drop.
const PEER: SessionId = SessionId(20);
/// Identity retained across all three physical placements.
const CLIP: ItemId = ItemId(731);
/// Original floor tile from the pickup fixture.
const TILE: [i32; 3] = [1200, 3400, 0];
/// Fractional placement inside the original tile.
const OFFSET: [f32; 3] = [0.25, 0.75, 0.125];
/// Distinct angles in degrees to detect axis swaps.
const ANGLES: [f32; 3] = [15.0, 35.0, 270.0];

/// Builds an independent ID 142 for the loose clip with XYZ `angles`.
fn message(angles: [f32; 3]) -> Vec<u8> {
    let mut body = vec![0x86, 0, 142, 0, 0, 4, 176, 0, 0, 13, 72, 0];
    body.extend(CLIP.0.to_be_bytes());
    for value in OFFSET.into_iter().chain(angles) {
        body.extend(value.to_be_bytes());
    }
    body
}

/// Drops a registered paperclip through the actual transfer handler.
///
/// # Errors
///
/// Propagates fixture, definition, transport and database failures.
///
/// # Panics
///
/// Requires the scene to have an authenticated owner.
fn dropped() -> anyhow::Result<Scene> {
    let mut scene = Scene::new()?;
    let defs = crate::test_registry::registry().definitions.clone();
    scene.definitions.register_plain("Paperclip", 3407, 10)?;
    let before = scene.live().to_character()?;
    let mut next = scene.live().clone();
    next.insert(Clothing::loot(CLIP, "Paperclip", &defs)?)?;
    profiles::save_inventory(
        &mut scene.db,
        PlayerId(1),
        17,
        &before,
        &next.to_character()?,
        None,
    )?;
    scene.hub.members.get_mut(&OWNER).unwrap().inventory = Some((PlayerId(1), next));
    scene.hub.items.definitions = Some(defs);
    scene.hub.dispatch(OWNER, &Scene::transfer(CLIP, TILE)?)?;
    scene.commit()?;
    drain(&mut scene.viewer, &mut transport()?)?;
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|notice| TIMELINE.with_borrow_mut(|events| events.push(notice)));
    Ok(scene)
}

/// Confirms the conditional update reaches only the other viewer and survives an exchange.
///
/// # Errors
///
/// Propagates fixture creation, view publication, storage and transfer failures.
///
/// # Panics
///
/// Fails on a lost rotation, stale placement, reused instance or sender echo.
#[test]
fn rotate_pick_up_trade_and_drop() -> anyhow::Result<()> {
    let mut scene = dropped()?;
    let mut peer = second(&mut scene, PEER)?;
    TIMELINE.with_borrow_mut(|events| {
        assert_eq!(events.as_slice(), [Notice::Joined(PEER)]);
        events.clear();
    });
    let (jobs, _rx) = mpsc::channel(1);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    drain(&mut peer, &mut transport()?)?;
    let before = profiles::floor_drops(&scene.db, 17)?.remove(0);
    let input = message(ANGLES);
    scene.hub.dispatch(OWNER, &input)?;
    assert!(scene.hub.dispatch(PEER, &input).is_err());
    assert_eq!(profiles::floor_drops(&scene.db, 17)?[0].body, before.body);
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    scene.commit()?;
    assert_eq!(received(&mut peer)?, input);
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    scene.hub.dispatch(OWNER, &input)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    TIMELINE.with_borrow(|events| {
        assert!(matches!(
            events.as_slice(),
            [Notice::Applied(Event {
                action: Action::PlaceItem { item: CLIP, .. },
                ..
            })]
        ))
    });
    let updated = profiles::floor_drops(&scene.db, 17)?.remove(0);
    let clip = Clothing::from_record(&updated.record, &scene.definitions)?;
    assert_eq!(clip.rotation(), Some(ANGLES));
    assert_eq!(updated.offsets()?, OFFSET);
    assert_eq!(updated.body, before.repositioned(&clip, OFFSET)?.body);
    assert!(before.save_placement(&scene.db, 17, &clip, OFFSET).is_err());
    scene.hub.dispatch(OWNER, &pickup(CLIP))?;
    scene.commit()?;
    assert_eq!(scene.saved()?.get(CLIP).unwrap().record(), updated.record);
    let pair = profiles::trade::Transfer::pair(
        [
            scene.hub.members[&OWNER].inventory.as_ref().unwrap(),
            scene.hub.members[&PEER].inventory.as_ref().unwrap(),
        ],
        [&[clip], &[]],
    )?;
    profiles::trade::commit(&mut scene.db, 17, &pair)?;
    for (generation, changed) in [OWNER, PEER].into_iter().zip(pair) {
        scene.hub.members.get_mut(&generation).unwrap().inventory =
            Some((changed.player, changed.next));
    }
    assert!(scene.saved()?.get(CLIP).is_none());
    scene.hub.dispatch(PEER, &Scene::transfer(CLIP, TILE)?)?;
    complete(&mut scene, PEER)?;
    let redrop = profiles::floor_drops(&scene.db, 17)?.remove(0);
    assert_eq!(redrop.record, updated.record);
    assert_eq!(redrop.offsets()?, [0.5, 0.5, 0.0]);
    Ok(())
}

/// Rejects invalid addresses, values and stale sessions before the policy callback.
///
/// # Errors
///
/// Propagates fixture setup, dispatch and database failures.
///
/// # Panics
///
/// Fails on admission of an invalid field or a fabricated initial pose.
#[test]
fn bounded_adjustment_and_veto() -> anyhow::Result<()> {
    let mut scene = dropped()?;
    let original = profiles::floor_drops(&scene.db, 17)?.remove(0);
    let body = message(ANGLES);
    assert!(scene.hub.dispatch(PEER, &body).is_err());
    for (offset, value) in [
        (16, -0.01_f32),
        (20, 1.1),
        (24, f32::NAN),
        (28, 361.0),
        (32, -0.1),
        (36, f32::INFINITY),
    ] {
        let mut bad = body.clone();
        bad[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        assert!(scene.hub.dispatch(OWNER, &bad).is_err());
    }
    assert!(scene.hub.dispatch(OWNER, &body[..39]).is_err());
    assert!(
        scene
            .hub
            .dispatch(OWNER, &[body.as_slice(), &[0]].concat())
            .is_err()
    );
    let mut other = body.clone();
    other[6] += 1;
    assert!(scene.hub.dispatch(OWNER, &other).is_err());
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] += 5.0;
    assert!(scene.hub.dispatch(OWNER, &body).is_err());
    scene.hub.members.get_mut(&OWNER).unwrap().position = POSITION;
    TIMELINE.with_borrow(|events| assert!(events.is_empty()));
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |_, _| crate::events::Decision::Cancel);
    scene.hub.dispatch(OWNER, &body)?;
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    assert_eq!(profiles::floor_drops(&scene.db, 17)?[0].body, original.body);
    assert!(!scene.hub.items.has_pending(OWNER));
    TIMELINE.with_borrow(|events| assert!(matches!(events.as_slice(), [Notice::Cancelled(_)])));
    Ok(())
}

/// Restores a prior explicit pose privately after a failed second write.
///
/// # Errors
///
/// Propagates fixture, database, dispatch and transport failures.
///
/// # Panics
///
/// Fails when the original setting is lost or the policy runs twice.
#[test]
fn failed_adjustment_corrects_owner() -> anyhow::Result<()> {
    let mut scene = dropped()?;
    let body = message(ANGLES);
    scene.hub.dispatch(OWNER, &body)?;
    scene.commit()?;
    let original = profiles::floor_drops(&scene.db, 17)?.remove(0);
    scene.db.execute_batch(
        "CREATE TRIGGER reject_pose BEFORE UPDATE ON floor_drops
        BEGIN SELECT RAISE(ABORT, 'blocked pose change'); END;",
    )?;
    scene.hub.dispatch(OWNER, &message([0.0; 3]))?;
    scene.commit()?;
    assert_eq!(received(&mut scene.viewer)?, body);
    assert_eq!(profiles::floor_drops(&scene.db, 17)?[0].body, original.body);
    TIMELINE.with_borrow(|events| {
        assert!(matches!(
            events.as_slice(),
            [Notice::Applied(_), Notice::Rejected(_)]
        ))
    });
    Ok(())
}
