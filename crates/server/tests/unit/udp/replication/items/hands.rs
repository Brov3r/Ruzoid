//! Timed equipment, private corrections and generation-safe hand visibility.

#[path = "held.rs"]
mod held;

use super::*;
use crate::events::Decision;

/// Online identity assigned by [Scene::new].
const ACTOR: OnlineId = OnlineId(4);

/// Rebinds the captured timed equip to `item`, `hand` and action `reference`.
///
/// # Panics
///
/// Requires the 129-byte Build 42.23.0 primary-hand fixture.
fn equip(item: ItemId, hand: Hand, reference: u8) -> Vec<u8> {
    let mut body = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/hand-primary.bin"
    ))
    .to_vec();
    body[3] = reference;
    body[61..65].copy_from_slice(&item.0.to_be_bytes());
    body[99] = u8::from(hand == Hand::Primary);
    body[112] = u8::from(hand == Hand::Both);
    body
}

/// Records events on the calling test thread for `scene`.
///
/// # Panics
///
/// Requires the event registry to have exactly one owner before registration.
fn observe(scene: &mut Scene) {
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|notice| TIMELINE.with_borrow_mut(|events| events.push(notice)));
}

/// Verifies every authoritative hand transition through SQLite and ordered replies.
///
/// # Errors
///
/// Propagates unexpected dispatch, transport or durable inventory failures.
///
/// # Panics
///
/// Fails on stale references, repeated decisions, wrong slots or premature publication.
#[test]
fn commit_hands() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let item = scene.item;
    let other = scene.live().items()[1].id();
    observe(&mut scene);
    let primary = equip(item, Hand::Primary, 9);
    scene.hub.dispatch(OWNER, &primary)?;
    assert!(scene.hub.dispatch(OWNER, &primary).is_err());
    let mut wire = transport()?;
    let replies = drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].0, 1);
    assert!(matches!(
        Packet::decode(&replies[0].1, Source::Server)?,
        Packet::TimedResult {
            action: ActionId(9),
            player: ACTOR,
            duration: Some(20)
        }
    ));
    assert!(scene.live().worn(item));
    scene.commit()?;
    let notices = drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(
        notices,
        [
            (0, scene.live().sync_clothing(ACTOR)?),
            (0, scene.live().sync_visuals(ACTOR)?),
            (0, scene.live().sync_hands(ACTOR)?),
            (
                1,
                Packet::TimedResult {
                    action: ActionId(9),
                    player: ACTOR,
                    duration: None
                }
                .encode()?
            ),
        ]
    );
    assert_eq!(scene.saved()?.hand_ids(), [Some(item), None]);
    assert!(!scene.live().worn(item));
    let event = Event {
        session: OWNER,
        action: Action::Equip {
            item,
            reference: ActionId(9),
            hand: Hand::Primary,
        },
    };
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [
                Notice::Started(event, Duration::from_millis(20)),
                Notice::Applied(event)
            ]
        )
    });
    assert!(
        scene
            .hub
            .dispatch(OWNER, &Scene::transfer(item, [1200, 3400, 0])?)
            .is_err()
    );
    let mut rewear = wear(ACTOR, item);
    rewear[3] = 10;
    assert!(scene.hub.dispatch(OWNER, &rewear).is_err());
    scene
        .hub
        .dispatch(OWNER, &equip(other, Hand::Secondary, 10))?;
    scene.commit()?;
    assert_eq!(scene.saved()?.hand_ids(), [Some(item), Some(other)]);
    scene.hub.dispatch(OWNER, &equip(item, Hand::Both, 11))?;
    scene.commit()?;
    assert_eq!(scene.saved()?.hand_ids(), [Some(item); 2]);
    assert_eq!(scene.live().items().len(), 5);
    assert!(scene.hub.dispatch(OWNER, &primary).is_err());
    drain(&mut scene.viewer, &mut wire)?;
    TIMELINE.with_borrow_mut(Vec::clear);
    let mut release = scene.unequip();
    release[3] = 12;
    scene.hub.dispatch(OWNER, &release)?;
    scene.commit()?;
    let replies = drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[1], (0, vec![0x86, 0, 19, 0, 4, 0, 0]));
    assert_eq!(scene.saved()?.hand_ids(), [None; 2]);
    assert!(!scene.live().worn(item));
    assert!(scene.saved()?.get(item).is_some());
    let event = Event {
        session: OWNER,
        action: Action::Release {
            item,
            reference: ActionId(12),
        },
    };
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [
                Notice::Started(event, Duration::from_millis(1000)),
                Notice::Applied(event)
            ]
        )
    });
    Ok(())
}

/// Confirms a short drop release leaves the item in inventory until ID 120.
///
/// # Errors
///
/// Propagates action, SQLite and owner delivery failures.
///
/// # Panics
///
/// Fails if a quick request affects a worn item or moves an item to the floor.
#[test]
fn release_before_drop() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let mut release = scene.unequip();
    release[3] = 10;
    release[76..84].copy_from_slice(&1.0_f64.to_be_bytes());
    release[93] = 1;
    release.extend_from_slice(b"\0\x04drop");
    assert!(scene.hub.dispatch(OWNER, &release).is_err());
    scene
        .hub
        .dispatch(OWNER, &equip(scene.item, Hand::Secondary, 9))?;
    scene.commit()?;
    let mut wire = transport()?;
    drain(&mut scene.viewer, &mut wire)?;
    scene.hub.dispatch(OWNER, &release)?;
    scene.commit()?;
    let replies = drain(&mut scene.viewer, &mut wire)?;
    assert!(matches!(
        Packet::decode(&replies[0].1, Source::Server)?,
        Packet::TimedResult {
            action: ActionId(10),
            player: ACTOR,
            duration: Some(20)
        }
    ));
    assert_eq!(scene.saved()?.hand_ids(), [None; 2]);
    assert!(scene.saved()?.get(scene.item).is_some());
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    Ok(())
}

/// Rejects a policy veto and a storage failure without publishing hand changes.
///
/// # Errors
///
/// Propagates unexpected dispatch, storage or delivery errors.
///
/// # Panics
///
/// Fails on success after refusal, changed storage or duplicate lifecycle events.
#[test]
fn veto_and_rollback() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let before = scene.saved()?.to_character()?;
    observe(&mut scene);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(5, |event, _| match event.action {
            Action::Equip {
                hand: Hand::Both, ..
            } => Decision::Cancel,
            _ => Decision::Allow,
        });
    let item = scene.item;
    scene.hub.dispatch(OWNER, &equip(item, Hand::Both, 9))?;
    let mut wire = transport()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, reject_action(ActionId(9), ACTOR)?.to_vec())]
    );
    assert!(scene.hub.items.pending.is_empty());
    scene.db.execute_batch(
        "CREATE TRIGGER reject_hands BEFORE UPDATE ON characters
        BEGIN SELECT RAISE(ABORT, 'write failure'); END;",
    )?;
    scene.hub.dispatch(OWNER, &equip(item, Hand::Primary, 10))?;
    complete(&mut scene, OWNER)?;
    let replies = drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(replies.len(), 2);
    assert_eq!(
        replies[1],
        (1, reject_action(ActionId(10), ACTOR)?.to_vec())
    );
    assert_eq!(scene.saved()?.to_character()?, before);
    assert_eq!(scene.live().to_character()?, before);
    assert!(scene.hub.members[&OWNER].hands.borrow().is_none());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(),[
        Notice::Cancelled(cancelled),Notice::Started(started,_),Notice::Rejected(rejected)
    ] if started==rejected && matches!(cancelled.action,Action::Equip{hand:Hand::Both,..})))
    });
    Ok(())
}

/// Checks that an old session cannot equip or release the replacement's hands.
///
/// # Errors
///
/// Propagates failed replacement admission, dispatch or inventory persistence.
///
/// # Panics
///
/// Fails if stale requests cancel the replacement action or alter its result.
#[test]
fn generation_reuse() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let request = equip(scene.item, Hand::Both, 9);
    observe(&mut scene);
    scene.hub.dispatch(OWNER, &request)?;
    scene.hub.leave(OWNER);
    assert!(scene.hub.items.pending.is_empty());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(),[
        Notice::Started(started,_),Notice::Cancelled(cancelled),Notice::Left(OWNER)
    ] if started==cancelled))
    });
    let next = SessionId(85);
    let saved = scene.saved()?;
    assert!(saved.worn(scene.item));
    let (mut presence, mut viewer) = Presence::pair(ACTOR, "Owner", 13, saved.appearance()?, 16);
    presence.inventory = Some((PlayerId(1), saved));
    scene.hub.enter(next, POSITION, presence);
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    scene.hub.dispatch(next, &request)?;
    assert!(
        scene
            .hub
            .dispatch(OWNER, &Packet::Cancel(ActionId(9)).encode()?)
            .is_err()
    );
    complete(&mut scene, next)?;
    assert_eq!(scene.saved()?.hand_ids(), [Some(scene.item); 2]);
    let release = Hands::Report {
        assigned: true,
        primary: None,
        secondary: None,
    }
    .encode()?;
    assert!(scene.hub.dispatch(OWNER, &release).is_err());
    assert_eq!(drain(&mut viewer, &mut transport()?)?.len(), 5);
    Ok(())
}

/// Returns the next channel-zero body tracking the owner for `viewer`, if ready.
///
/// # Errors
///
/// Propagates mailbox changes and delivery errors.
///
/// # Panics
///
/// Fails on a missing owner track or an unexpected delivery mode.
fn next_owner(viewer: &mut Viewer) -> anyhow::Result<Option<Body>> {
    let now = Instant::now();
    viewer.refresh(now)?;
    Ok(viewer
        .tracks
        .get_mut(&ACTOR)
        .unwrap()
        .next(ACTOR, now)?
        .map(|(body, mode)| {
            assert_eq!(mode, Mode::Ordered(Channel(0)));
            body
        }))
}

/// Checks visibility reentry, hidden bag contents and private ID 19 corrections.
///
/// # Errors
///
/// Propagates admission, visibility, inventory, transport and SQLite failures.
///
/// # Panics
///
/// Fails on an unauthorized mutation, extra action, leaked child, stale
/// introduction or public correction sent to an observer.
#[test]
fn public_hands_and_private_reports() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let item = scene.item;
    let bag = ItemId(i32::MAX);
    scene.definitions.clothing.insert(
        "Bag_Schoolbag".into(),
        (43, "Bag_SchoolBag".into(), "base:back".into()),
    );
    let mut inventory = scene.live().clone();
    inventory.insert(Clothing::schoolbag(bag, &scene.definitions)?)?;
    inventory.set_worn(item, false)?;
    inventory.move_to_bag(bag, item)?;
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1",
        [inventory.to_character()?],
    )?;
    let actor = scene.hub.members.get_mut(&OWNER).unwrap();
    actor.appearance = inventory.appearance()?;
    actor.inventory = Some((PlayerId(1), inventory));
    let peer = SessionId(33);
    let mut viewer = second(&mut scene, peer)?;
    assert_eq!(&next_owner(&mut viewer)?.unwrap()[..5], &[0x86, 0, 7, 0, 4]);
    assert!(next_owner(&mut viewer)?.is_none());

    let far = [10.5, 10.5, 0.0];
    scene.hub.members.get_mut(&peer).unwrap().position = far;
    let changes = scene.hub.index.upsert(peer, far, 13);
    scene.hub.notify(changes);
    assert!(next_owner(&mut viewer)?.is_none());
    observe(&mut scene);
    assert!(
        scene
            .hub
            .dispatch(OWNER, &equip(item, Hand::Both, 9))
            .is_err()
    );
    scene.hub.dispatch(OWNER, &equip(bag, Hand::Both, 9))?;
    let echo = Hands::Report {
        assigned: true,
        primary: Some(bag),
        secondary: Some(bag),
    }
    .encode()?;
    scene.hub.dispatch(OWNER, &echo)?;
    scene.commit()?;
    let public = scene.live().sync_public_hands(ACTOR)?;
    let private = scene.live().sync_hands(ACTOR)?;
    assert!(private.len() > public.len());
    let mut wire = transport()?;
    let notices = drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(notices.len(), 3);
    assert_eq!(notices[1].1, private);
    assert!(next_owner(&mut viewer)?.is_none());
    let mut observer_wire = transport()?;
    assert!(drain(&mut viewer, &mut observer_wire)?.is_empty());

    scene.hub.members.get_mut(&peer).unwrap().position = POSITION;
    let changes = scene.hub.index.upsert(peer, POSITION, 13);
    scene.hub.notify(changes);
    assert_eq!(&next_owner(&mut viewer)?.unwrap()[..5], &[0x86, 0, 7, 0, 4]);
    assert_eq!(&*next_owner(&mut viewer)?.unwrap(), public);
    assert!(next_owner(&mut viewer)?.is_none());
    scene.hub.dispatch(OWNER, &echo)?;
    let unassigned = Hands::Report {
        assigned: false,
        primary: None,
        secondary: None,
    }
    .encode()?;
    scene.hub.dispatch(OWNER, &unassigned)?;
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    let forged = Hands::Report {
        assigned: true,
        primary: Some(item),
        secondary: None,
    }
    .encode()?;
    scene.hub.dispatch(OWNER, &forged)?;
    assert_eq!(drain(&mut scene.viewer, &mut wire)?, [(0, private)]);
    assert!(next_owner(&mut viewer)?.is_none());
    assert!(drain(&mut viewer, &mut observer_wire)?.is_empty());
    let saved = scene.saved()?;
    assert_eq!(saved.hand_ids(), [Some(bag); 2]);
    assert!(saved.in_bag(bag, item).is_some());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(),[
        Notice::Started(started,_),Notice::Applied(applied)
    ] if started==applied))
    });

    // A fresh actor has no watch history. Introduction must rebuild the
    // observer-safe bytes from the committed inventory before first motion.
    let mut restarted = Hub::default();
    let (mut owner, _owner_viewer) = Presence::pair(ACTOR, "Owner", 13, saved.appearance()?, 16);
    owner.inventory = Some((PlayerId(1), saved));
    restarted.enter(SessionId(66), POSITION, owner);
    let (observer, mut new_viewer) = Presence::pair(
        OnlineId(8),
        "Peer",
        13,
        scene.hub.members[&peer]
            .inventory
            .as_ref()
            .unwrap()
            .1
            .appearance()?,
        16,
    );
    restarted.enter(SessionId(67), POSITION, observer);
    assert_eq!(
        &next_owner(&mut new_viewer)?.unwrap()[..5],
        &[0x86, 0, 7, 0, 4]
    );
    assert_eq!(&*next_owner(&mut new_viewer)?.unwrap(), public);
    assert!(next_owner(&mut new_viewer)?.is_none());
    Ok(())
}
