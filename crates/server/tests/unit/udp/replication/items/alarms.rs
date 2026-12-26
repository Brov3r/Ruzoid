//! AlarmClock2 schedules through dispatch, SQLite, floor ownership and reload.

use super::*;
use protocol::character::Alarm;

/// Unique test clock instance.
const CLOCK: ItemId = ItemId(731);
/// Schedule corresponding to the server's initial time bucket.
const RING: Alarm = Alarm {
    hour: 9,
    minute: 0,
    enabled: true,
    suppressed: -1,
};
/// Different disabled initial setting for the stored alarm.
const OFF: Alarm = Alarm {
    hour: 13,
    minute: 30,
    enabled: false,
    suppressed: -1,
};

/// Initializes a durable clock and the same registration as the production dictionary.
///
/// # Errors
///
/// Propagates fixture, definition and database failures.
///
/// # Panics
///
/// Requires the scene to have an authenticated owner.
fn clock_scene() -> anyhow::Result<Scene> {
    let mut scene = Scene::new()?;
    let defs = crate::test_registry::registry().definitions.clone();
    scene
        .definitions
        .clothing
        .insert("AlarmClock2".into(), defs.clothing["AlarmClock2"].clone());
    let before = scene.live().to_character()?;
    let mut next = scene.live().clone();
    next.insert(Clothing::alarm_clock(CLOCK, OFF, &defs)?)?;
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
    scene.hub.items.hours = 9.0;
    Ok(scene)
}

/// Builds the player or `floor` form, using `actor` for player references.
///
/// An absent `alarm` selects the short stop message.
fn message(floor: bool, actor: u8, alarm: Option<Alarm>) -> Vec<u8> {
    let mut body = if floor {
        vec![0x86, 0, 141, 0, 0, 4, 176, 0, 0, 13, 72, 0]
    } else {
        vec![0x86, 0, 140, 0, actor]
    };
    body.extend(CLOCK.0.to_be_bytes());
    body.push(u8::from(alarm.is_none()));
    if let Some(alarm) = alarm {
        for value in [alarm.hour, alarm.minute, alarm.suppressed] {
            body.extend(value.to_be_bytes());
        }
        body.push(u8::from(alarm.enabled));
    }
    body
}

/// Reads exactly one reliable, unordered message from `viewer`.
///
/// # Errors
///
/// Propagates session and framing failures.
///
/// # Panics
///
/// Fails on duplicate delivery, fragmentation or an unexpected mode.
pub(super) fn received(viewer: &mut Viewer) -> anyhow::Result<Vec<u8>> {
    let mut out = vec![];
    let count = viewer
        .delivery
        .poll(&viewer.tracks, &mut transport()?, &mut out, 16)?;
    assert_eq!(count, 1);
    let Datagram::Data { records, .. } = Datagram::decode(&out[0])? else {
        panic!("missing reliable item update")
    };
    assert_eq!(records.len(), 1);
    assert!(matches!(records[0].delivery, Delivery::Reliable(_)));
    assert!(records[0].fragment.is_none());
    Ok(records[0].body.to_vec())
}

/// Confirms a single personal change and stop persist without replay decisions.
///
/// # Errors
///
/// Propagates fixture, dispatch, delivery and database failures.
///
/// # Panics
///
/// Fails on early publication, wrong actor or a changed schedule after stopping.
#[test]
fn carried_change_and_stop() -> anyhow::Result<()> {
    let mut scene = clock_scene()?;
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|event| TIMELINE.with_borrow_mut(|log| log.push(event)));
    let set = message(false, 0, Some(RING));
    let stop = message(false, 0, None);
    assert!(scene.hub.dispatch(OWNER, &stop).is_err());
    scene.hub.dispatch(OWNER, &set)?;
    assert!(scene.hub.dispatch(OWNER, &set).is_err());
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    assert_eq!(scene.saved()?.get(CLOCK).unwrap().alarm(), Some(OFF));
    TIMELINE.with_borrow(|log| assert!(log.is_empty()));
    scene.commit()?;
    assert_eq!(received(&mut scene.viewer)?, message(false, 4, Some(RING)));
    scene.hub.dispatch(OWNER, &set)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    scene.hub.dispatch(OWNER, &stop)?;
    scene.commit()?;
    assert_eq!(received(&mut scene.viewer)?, message(false, 4, None));
    assert_eq!(
        scene.saved()?.get(CLOCK).unwrap().alarm(),
        Some(Alarm {
            suppressed: 0,
            ..RING
        })
    );
    scene.hub.dispatch(OWNER, &stop)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    TIMELINE.with_borrow(|log| {
        assert!(matches!(
            log.as_slice(),
            [
                Notice::Applied(Event {
                    action: Action::AlarmClock {
                        stop: false,
                        square: None,
                        ..
                    },
                    ..
                }),
                Notice::Applied(Event {
                    action: Action::AlarmClock {
                        stop: true,
                        square: None,
                        ..
                    },
                    ..
                })
            ]
        ))
    });
    Ok(())
}

/// Verifies rejection before admission and private cancellation correction.
///
/// # Errors
///
/// Propagates setup, validation, storage and delivery failures.
///
/// # Panics
///
/// Fails if a stale or malformed proposal is applied or an observer receives a correction.
#[test]
fn invalid_or_cancelled() -> anyhow::Result<()> {
    let mut scene = clock_scene()?;
    let mut peer = second(&mut scene, SessionId(20))?;
    let set = message(false, 0, Some(RING));
    assert!(scene.hub.dispatch(SessionId(20), &set).is_err());
    assert!(scene.hub.dispatch(SessionId(21), &set).is_err());
    for bad in [
        message(false, 1, Some(RING)),
        message(false, 0, Some(Alarm { minute: 1, ..RING })),
        message(
            false,
            0,
            Some(Alarm {
                suppressed: 30,
                ..RING
            }),
        ),
        message(true, 0, Some(RING)),
        set[..set.len() - 1].to_vec(),
        [set.as_slice(), &[1]].concat(),
    ] {
        assert!(scene.hub.dispatch(OWNER, &bad).is_err());
    }
    assert!(!scene.hub.items.has_pending(OWNER));
    let policy = Arc::get_mut(&mut scene.hub.events).unwrap();
    policy.before(0, |event, edit| {
        assert!(matches!(
            event.action,
            Action::AlarmClock {
                item: CLOCK,
                square: None,
                stop: false
            }
        ));
        assert!(matches!(edit, Edit::None));
        crate::events::Decision::Cancel
    });
    scene.hub.dispatch(OWNER, &set)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    assert_eq!(received(&mut scene.viewer)?, message(false, 4, Some(OFF)));
    assert_eq!(scene.saved()?.get(CLOCK).unwrap().alarm(), Some(OFF));
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    Ok(())
}

/// Updates the exact floor insertion and verifies the subsequent pickup.
///
/// # Errors
///
/// Propagates dispatch, storage, restoration and delivery errors.
///
/// # Panics
///
/// Fails on missing audience checks, races, wrong identity or a stale pickup.
#[test]
fn floor_edit_and_pickup() -> anyhow::Result<()> {
    let mut scene = clock_scene()?;
    let mut wire = transport()?;
    let mut other = second(&mut scene, SessionId(20))?;
    scene
        .hub
        .dispatch(OWNER, &Scene::transfer(CLOCK, [1200, 3400, 0])?)?;
    scene.commit()?;
    drain(&mut scene.viewer, &mut wire)?;
    drain(&mut other, &mut transport()?)?;
    let before = profiles::floor_drops(&scene.db, 17)?.remove(0);
    let set = message(true, 0, Some(RING));
    let mut wrong = set.clone();
    wrong[6] += 1;
    assert!(scene.hub.dispatch(OWNER, &wrong).is_err());
    assert!(
        scene
            .hub
            .dispatch(OWNER, &message(false, 0, Some(RING)))
            .is_err()
    );
    scene.hub.dispatch(OWNER, &set)?;
    assert!(scene.hub.dispatch(SessionId(20), &set).is_err());
    assert_eq!(
        profiles::floor_drops(&scene.db, 17)?[0].record,
        before.record
    );
    scene.commit()?;
    assert_eq!(received(&mut scene.viewer)?, set);
    assert_eq!(received(&mut other)?, set);
    let updated = profiles::floor_drops(&scene.db, 17)?.remove(0);
    let clock = Clothing::alarm_clock(CLOCK, RING, &scene.definitions)?;
    assert_eq!(updated.body, before.with_alarm(&clock)?.body);
    assert!(before.save_alarm(&scene.db, 17, &clock).is_err());
    assert_eq!(updated.record, clock.record());
    scene.hub.dispatch(OWNER, &pickup(CLOCK))?;
    scene.commit()?;
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    assert_eq!(scene.saved()?.get(CLOCK).unwrap().alarm(), Some(RING));
    Ok(())
}
