//! Held lights through the tick, activation, battery use and replay.

use super::*;

/// A synthetic positive inventory instance for the light.
const LIGHT: ItemId = ItemId(731);

/// Builds an ID 143 for `actor` with the requested `active` state and `uses`.
fn message(actor: u8, active: bool, uses: i32) -> Vec<u8> {
    let mut body = vec![0x86, 0, 143, 0, actor];
    body.extend(LIGHT.0.to_be_bytes());
    body.push(u8::from(active));
    body.extend(uses.to_be_bytes());
    body
}

/// Sets up the real dictionary entry and stored player, optionally with a `held` light.
///
/// # Errors
///
/// Propagates fixture, definition and database failures.
///
/// # Panics
///
/// Requires the scene to have an authenticated owner.
fn supplied(held: bool) -> anyhow::Result<Scene> {
    let mut scene = Scene::new()?;
    let defs = crate::test_registry::registry().definitions.clone();
    scene
        .definitions
        .clothing
        .insert("HandTorch".into(), defs.clothing["HandTorch"].clone());
    let before = scene.live().to_character()?;
    let mut next = scene.live().clone();
    next.insert(Clothing::loot(LIGHT, "HandTorch", &defs)?)?;
    if held {
        next.equip(LIGHT, Hand::Both)?;
    }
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
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|notice| TIMELINE.with_borrow_mut(|events| events.push(notice)));
    Ok(scene)
}

/// Builds a primary-slot HandTorch report for the indicated `uses`.
fn stats(uses: u16) -> Vec<u8> {
    let mut body = vec![0x86, 0, 136, 7, 0, 0];
    body.extend(LIGHT.0.to_be_bytes());
    body.extend(10_i32.to_be_bytes());
    body.extend(i32::from(uses).to_be_bytes());
    body.extend((f32::from(uses) * 0.006).to_be_bytes());
    body.push(0);
    body.extend(1.0_f32.to_be_bytes());
    body.extend([0, 0]);
    body
}

/// A report cannot create a debit, override a committed charge or race a switch.
///
/// # Errors
///
/// Propagates scene setup, dispatch, storage and transport failures.
///
/// # Panics
///
/// Fails on a premature correction, extra policy event or unsaved inventory edit.
#[test]
fn held_light_stats() -> anyhow::Result<()> {
    let mut scene = supplied(true)?;
    let mut wire = transport()?;
    let mismatch = stats(165);
    assert!(scene.hub.dispatch(SessionId(13), &mismatch).is_err());
    assert!(supplied(false)?.hub.dispatch(OWNER, &mismatch).is_err());
    let mut foreign = mismatch.clone();
    foreign[5] = 1;
    assert!(scene.hub.dispatch(OWNER, &foreign).is_err());
    scene.hub.items.settlements.insert(OWNER);
    assert!(scene.hub.dispatch(OWNER, &mismatch).is_err());
    scene.hub.items.settlements.remove(&OWNER);
    scene.hub.dispatch(OWNER, &message(0, true, 166))?;
    assert!(scene.hub.dispatch(OWNER, &mismatch).is_err());
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    scene.commit()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, message(4, true, 166))]
    );
    TIMELINE.with_borrow_mut(Vec::clear);
    let before = scene.saved()?.to_character()?;
    scene.hub.dispatch(OWNER, &stats(166))?;
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    scene.hub.dispatch(OWNER, &mismatch)?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, message(4, true, 166))]
    );
    assert!(!scene.hub.items.has_pending(OWNER));
    assert_eq!(scene.saved()?.to_character()?, before);
    assert_eq!(scene.live().to_character()?, before);
    TIMELINE.with_borrow(|events| assert!(events.is_empty()));
    Ok(())
}

/// Verifies activation, one debit per bucket, public cache refresh and private correction.
///
/// # Errors
///
/// Propagates dispatch, transport, fixture and storage failures.
///
/// # Panics
///
/// Fails on premature publication, double expenditure or client authority over charge.
#[test]
fn committed_power_and_charge() -> anyhow::Result<()> {
    let mut scene = supplied(true)?;
    let mut wire = transport()?;
    let start = message(0, true, 166);
    scene.hub.dispatch(OWNER, &start)?;
    assert!(scene.hub.dispatch(OWNER, &start).is_err());
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    assert_eq!(
        scene.saved()?.get(LIGHT).unwrap().flashlight(),
        Some((false, 166))
    );
    scene.commit()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, message(4, true, 166))]
    );
    scene.hub.dispatch(OWNER, &start)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    let (jobs, mut rx) = mpsc::channel(2);
    let boundary = Duration::from_millis(37_500);
    scene
        .hub
        .settle(&jobs, 17, boundary - Duration::from_millis(1));
    assert!(rx.is_empty());
    scene.hub.settle(&jobs, 17, boundary);
    scene.hub.settle(&jobs, 17, boundary);
    let Work::Inventory(job) = rx.try_recv()? else {
        panic!("missing light debit")
    };
    assert!(rx.is_empty());
    job.run(&mut scene.db);
    scene.hub.settle(&jobs, 17, boundary);
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, message(4, true, 165))]
    );
    assert_eq!(
        scene.saved()?.get(LIGHT).unwrap().flashlight(),
        Some((true, 165))
    );
    assert_eq!(
        scene.hub.members[&OWNER].hands.borrow().as_deref(),
        Some(scene.live().sync_public_hands(OnlineId(4))?.as_slice())
    );
    scene.hub.dispatch(OWNER, &message(0, false, 166))?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, message(4, true, 165))]
    );
    assert!(scene.hub.items.pending.is_empty());
    scene.hub.dispatch(OWNER, &message(0, false, 165))?;
    scene.commit()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, message(4, false, 165))]
    );
    TIMELINE.with_borrow(|events| {
        assert!(matches!(
            events.as_slice(),
            [
                Notice::Applied(Event {
                    action: Action::ActivateItem {
                        item: LIGHT,
                        active: true
                    },
                    ..
                }),
                Notice::Applied(Event {
                    action: Action::UseCharge { item: LIGHT },
                    ..
                }),
                Notice::Applied(Event {
                    action: Action::ActivateItem {
                        item: LIGHT,
                        active: false
                    },
                    ..
                }),
            ]
        ))
    });
    Ok(())
}

/// Rejects foreign sessions, unheld and malformed reports, cancellation and write failure.
///
/// # Errors
///
/// Propagates fixture, transport, dispatch and SQLite errors.
///
/// # Panics
///
/// Fails on a granted foreign action, unexpected public reply or modified charge.
#[test]
fn authority_and_veto() -> anyhow::Result<()> {
    let mut scene = supplied(true)?;
    let mut wire = transport()?;
    let request = message(0, true, 166);
    assert!(supplied(false)?.hub.dispatch(OWNER, &request).is_err());
    assert!(scene.hub.dispatch(SessionId(13), &request).is_err());
    assert!(scene.hub.dispatch(OWNER, &message(1, true, 166)).is_err());
    assert!(scene.hub.dispatch(OWNER, &request[..13]).is_err());
    assert!(
        scene
            .hub
            .dispatch(OWNER, &[request.as_slice(), &[0]].concat())
            .is_err()
    );
    scene.hub.items.settlements.insert(OWNER);
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    scene.hub.items.settlements.remove(&OWNER);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |_, _| crate::events::Decision::Cancel);
    scene.hub.dispatch(OWNER, &request)?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, message(4, false, 166))]
    );
    assert!(scene.hub.items.pending.is_empty());
    TIMELINE.with_borrow(|events| assert!(matches!(events.as_slice(), [Notice::Cancelled(_)])));
    let mut failed = supplied(true)?;
    failed.db.execute_batch(
        "CREATE TRIGGER reject_power BEFORE UPDATE ON characters
        BEGIN SELECT RAISE(ABORT, 'blocked light update'); END;",
    )?;
    failed.hub.dispatch(OWNER, &request)?;
    failed.commit()?;
    assert_eq!(
        drain(&mut failed.viewer, &mut transport()?)?,
        [(1, message(4, false, 166))]
    );
    assert_eq!(
        failed.saved()?.get(LIGHT).unwrap().flashlight(),
        Some((false, 166))
    );
    TIMELINE.with_borrow(|events| assert!(matches!(events.as_slice(), [Notice::Rejected(_)])));
    Ok(())
}

/// Materializes real map slots once and checks their stateful loot on reopening.
///
/// # Errors
///
/// Propagates initialization, discovery and database errors.
///
/// # Panics
///
/// Requires one suitable seed per address and an identical persisted second read.
#[test]
fn fresh_dresser_and_storage() -> anyhow::Result<()> {
    let scene = Scene::new()?;
    let defs = crate::test_registry::registry().definitions.clone();
    let mut db = scene.db;
    crate::bootstrap::restore(&db)?;
    profiles::restore_inventory(&db, 17, &scene.definitions)?;
    for (square, profile) in [
        ([10627, 9801, 0], world::loot::Profile::Dresser),
        ([10602, 9613, 0], world::loot::Profile::Storage),
    ] {
        let target = Container::Object {
            square,
            object: 2,
            index: 0,
        };
        let seed = (0_i64..512)
            .map(|i| (i << 32) + 17)
            .find(|seed| {
                let seed = seed.cast_unsigned();
                world::loot::alarm_clock(seed, square, 2, 0, profile).is_some()
                    || world::loot::flashlight(seed, square, 2, 0, profile).is_some()
            })
            .unwrap();
        db.execute("UPDATE world_state SET seed=?1", [seed])?;
        let first = profiles::discover(&mut db, 17, target, &defs)?;
        let second = profiles::discover(&mut db, 17, target, &defs)?;
        let matches = |item: &&Clothing| match profile {
            world::loot::Profile::Dresser => item.alarm().is_some_and(|alarm| !alarm.enabled),
            _ => matches!(item.flashlight(), Some((false, 142 | 166))),
        };
        assert_eq!(first.contents.iter().filter(matches).count(), 1);
        assert!(
            first
                .contents
                .iter()
                .map(Clothing::record)
                .eq(second.contents.iter().map(Clothing::record))
        );
    }
    Ok(())
}
