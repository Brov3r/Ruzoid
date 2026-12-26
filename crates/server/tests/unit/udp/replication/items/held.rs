//! Direct one-instance hand drops through the tick and SQLite worker.

use super::*;

/// Approved ground-level square beneath the fixture's owner.
const SQUARE: Square = Square {
    x: 1200,
    y: 3400,
    z: 0,
};

/// Creates a source-derived primary-slot ID 33 request selecting `flags`.
fn request(flags: u8) -> Vec<u8> {
    let mut body = vec![0x86, 0, 33, 0, 0];
    body.extend(SQUARE.x.to_be_bytes());
    body.extend(SQUARE.y.to_be_bytes());
    body.extend([0, flags]);
    body
}

/// Equips the first garment in `hand` and drains the timed exchange.
///
/// # Errors
///
/// Propagates fixture admission, inventory persistence or delivery failures.
///
/// # Panics
///
/// Requires the initial equip to commit successfully.
fn equipped(hand: Hand) -> anyhow::Result<Scene> {
    let mut scene = Scene::new()?;
    scene.hub.dispatch(OWNER, &equip(scene.item, hand, 9))?;
    scene.commit()?;
    drain(&mut scene.viewer, &mut transport()?)?;
    observe(&mut scene);
    Ok(scene)
}

/// Confirms a shared item leaves both hands exactly once after the commit.
///
/// # Errors
///
/// Propagates setup, dispatch, delivery and durable inventory failures.
///
/// # Panics
///
/// Fails on premature publication, duplicate decisions or fabricated references.
#[test]
fn shared_drop_once() -> anyhow::Result<()> {
    let mut scene = equipped(Hand::Both)?;
    let mut wire = transport()?;
    let item = scene.item;
    let original = scene.live().get(item).unwrap().record().to_vec();
    let counters = scene.hub.members[&OWNER].completed;
    let event = Event {
        session: OWNER,
        action: Action::DropHeld {
            item,
            hand: Hand::Both,
            square: SQUARE,
        },
    };
    scene.hub.dispatch(OWNER, &request(3))?;
    assert!(scene.hub.dispatch(OWNER, &request(3)).is_err());
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(9)).encode()?)?;
    assert!(scene.hub.items.pending[&OWNER].reference.is_none());
    assert_eq!(scene.live().hand_ids(), [Some(item); 2]);
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    scene.commit()?;
    assert!(scene.hub.dispatch(OWNER, &request(3)).is_err());
    assert_eq!(scene.hub.members[&OWNER].completed, counters);
    assert_eq!(scene.saved()?.hand_ids(), [None; 2]);
    assert!(scene.live().get(item).is_none());
    let rows = profiles::floor_drops(&scene.db, 17)?;
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].item, rows[0].square), (item, SQUARE));
    assert_eq!(rows[0].record, original);
    let replies = drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(
        replies,
        [
            (0, scene.live().sync_hands(ACTOR)?),
            (
                1,
                Packet::Remove {
                    target: Container::Inventory(Actor::Online(ACTOR)),
                    item,
                }
                .encode()?
            ),
            (1, rows[0].body.clone())
        ]
    );
    assert_eq!(
        profiles::restore_inventory(&scene.db, 17, &scene.definitions)?.len(),
        1
    );
    TIMELINE.with_borrow(|v| assert_eq!(v.as_slice(), [Notice::Applied(event)]));
    Ok(())
}

/// Checks independent hands and rejects partial application of a two-item request.
///
/// # Errors
///
/// Propagates fixture, transaction or notification failures.
///
/// # Panics
///
/// Fails on an incorrect item selection, lost second item or partial dual drop.
#[test]
fn independent_slots() -> anyhow::Result<()> {
    let mut scene = equipped(Hand::Primary)?;
    let other = scene.live().items()[1].id();
    scene
        .hub
        .dispatch(OWNER, &equip(other, Hand::Secondary, 10))?;
    scene.commit()?;
    let mut wire = transport()?;
    drain(&mut scene.viewer, &mut wire)?;
    assert!(scene.hub.dispatch(OWNER, &request(3)).is_err());
    assert!(!scene.hub.items.has_pending(OWNER));
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(0, scene.live().sync_hands(ACTOR)?)]
    );
    scene.hub.dispatch(OWNER, &request(2))?;
    scene.commit()?;
    assert_eq!(scene.saved()?.hand_ids(), [Some(scene.item), None]);
    assert_eq!(profiles::floor_drops(&scene.db, 17)?[0].item, other);
    scene.hub.dispatch(OWNER, &request(1))?;
    scene.commit()?;
    assert_eq!(scene.saved()?.hand_ids(), [None, None]);
    assert_eq!(profiles::floor_drops(&scene.db, 17)?[1].item, scene.item);
    Ok(())
}

/// Protects player identity, exact position and the non-throwing subset.
///
/// # Errors
///
/// Propagates fixture setup and database failures.
///
/// # Panics
///
/// Fails if a stale, malformed, distant or empty-slot request starts an action.
#[test]
fn authority_and_bounds() -> anyhow::Result<()> {
    let mut scene = equipped(Hand::Secondary)?;
    let mut body = request(2);
    assert!(scene.hub.dispatch(SessionId(99), &body).is_err());
    for (offset, value) in [(4, 1), (8, 177), (13, 1), (14, 1), (14, 0)] {
        let mut bad = body.clone();
        bad[offset] = value;
        assert!(scene.hub.dispatch(OWNER, &bad).is_err());
    }
    assert!(scene.hub.dispatch(OWNER, &body[..14]).is_err());
    body.push(0);
    assert!(scene.hub.dispatch(OWNER, &body).is_err());
    let mut thrown = request(5);
    thrown.extend([0; 9]);
    assert!(scene.hub.dispatch(OWNER, &thrown).is_err());
    assert!(!scene.hub.items.has_pending(OWNER));
    assert_eq!(scene.saved()?.hand_ids(), [None, Some(scene.item)]);
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    Ok(())
}

/// Checks policy cancellation, post-decision movement and database rollback.
///
/// # Errors
///
/// Propagates fixture, storage, dispatch or hand correction failures.
///
/// # Panics
///
/// Fails if a refusal publishes a world item or changes either inventory.
#[test]
fn failed_drop_restores_hands() -> anyhow::Result<()> {
    for reason in ["veto", "movement", "database"] {
        let mut scene = equipped(Hand::Primary)?;
        let before = scene.saved()?.to_character()?;
        if reason == "veto" {
            Arc::get_mut(&mut scene.hub.events)
                .unwrap()
                .before(0, |event, edit| {
                    assert!(matches!(event.action, Action::DropHeld { .. }));
                    assert!(matches!(edit, Edit::None));
                    Decision::Cancel
                });
        }
        scene.hub.dispatch(OWNER, &request(1))?;
        if reason == "movement" {
            scene.hub.members.get_mut(&OWNER).unwrap().position[0] += 1.0;
            let (jobs, mut rx) = mpsc::channel(1);
            scene.expire(&jobs);
            assert!(rx.try_recv().is_err());
        } else if reason == "database" {
            scene.db.execute_batch(
                "CREATE TRIGGER reject_drop BEFORE INSERT ON floor_drops
                 BEGIN SELECT RAISE(ABORT, 'placement failed'); END;",
            )?;
            complete(&mut scene, OWNER)?;
        }
        assert!(!scene.hub.items.has_pending(OWNER));
        assert_eq!(scene.saved()?.to_character()?, before);
        assert_eq!(scene.live().to_character()?, before);
        assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
        assert!(scene.hub.items.chunks.is_empty());
        assert_eq!(
            drain(&mut scene.viewer, &mut transport()?)?,
            [(0, scene.live().sync_hands(ACTOR)?)]
        );
        TIMELINE.with_borrow(|v| {
            if reason == "veto" {
                assert!(matches!(v.as_slice(), [Notice::Cancelled(_)]));
            } else {
                assert!(matches!(v.as_slice(), [Notice::Rejected(_)]));
            }
        });
    }
    Ok(())
}

/// Checks that a departing generation can cancel only an unsubmitted drop.
///
/// # Errors
///
/// Propagates fixture admission, dispatch, delivery and database failures.
///
/// # Panics
///
/// Fails if the selected item vanishes, duplicates or publishes twice.
#[test]
fn departure_before_and_after_submission() -> anyhow::Result<()> {
    for submitted in [false, true] {
        let mut scene = equipped(Hand::Both)?;
        let (jobs, mut rx) = mpsc::channel(1);
        scene.hub.dispatch(OWNER, &request(1))?;
        if submitted {
            scene.expire(&jobs);
        }
        scene.hub.leave(OWNER);
        assert!(scene.hub.dispatch(OWNER, &request(1)).is_err());
        if submitted {
            let Work::Inventory(job) = rx.try_recv()? else {
                panic!("expected direct hand drop")
            };
            job.run(&mut scene.db);
            scene.hub.settle(&jobs, 17, Duration::ZERO);
            TIMELINE.with_borrow(|v| {
                assert!(matches!(
                    v.as_slice(),
                    [Notice::Left(OWNER), Notice::Applied(_)]
                ));
            });
        } else {
            TIMELINE.with_borrow(|v| {
                assert!(matches!(
                    v.as_slice(),
                    [Notice::Cancelled(_), Notice::Left(OWNER)]
                ));
            });
        }
        assert!(rx.try_recv().is_err());
        assert_eq!(scene.saved()?.get(scene.item).is_none(), submitted);
        assert_eq!(
            profiles::floor_drops(&scene.db, 17)?.len(),
            usize::from(submitted)
        );
        assert_eq!(
            scene.hub.items.square(SQUARE).count(),
            usize::from(submitted)
        );
    }
    Ok(())
}
