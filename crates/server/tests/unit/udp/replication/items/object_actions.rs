//! Private, replay-safe refusals for unsupported object and ground interactions.

use super::*;

/// Complete registered fixture and offset of its embedded character OnlineID.
const DOORS: [(&[u8], usize); 5] = [
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/door-unlock.bin"),
        47,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/door-open-rear.bin"),
        45,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/door-close-rear.bin"),
        46,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/door-open-front.bin"),
        45,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/door-close-front.bin"),
        46,
    ),
];

/// Object requests from the separate household session with independent references.
const CASES: [(&[u8], usize); 9] = [
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/curtain-toggle.bin"),
        46,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/radio-power.bin"),
        62,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/window-toggle.bin"),
        45,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/curtain-remove.bin"),
        47,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/plow-ground.bin"),
        40,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/take-water.bin"),
        45,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/stove-toggle.bin"),
        47,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/light-toggle.bin"),
        47,
    ),
    (
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/bulb-remove.bin"),
        67,
    ),
];

/// Drives the live dispatch and fallback order for `body` from `session`.
///
/// # Panics
///
/// Fails if the unsupported request is accepted by any handler in `scene`.
fn refused(scene: &mut Scene, session: SessionId, body: &[u8]) {
    assert!(scene.hub.dispatch(session, body).is_err());
    scene.hub.decline_request(session, body);
}

/// Every validated request consumes one refusal despite repeats or a new payload.
///
/// # Errors
///
/// Propagates fixture, storage, transport or response errors.
///
/// # Panics
///
/// Fails on duplicate replies, leaked effects, an event decision or a changed save.
#[test]
fn object_action_refusal() -> anyhow::Result<()> {
    // Each admitted generation has a four-refusal budget per second.
    for batch in CASES.chunks(4).chain(DOORS.chunks(4)) {
        let (mut scene, mut witness) = room()?;
        let original = scene.saved()?.to_character()?;
        let mut wire = transport()?;
        for &(body, _) in batch {
            refused(&mut scene, OWNER, body);
            assert_eq!(
                drain(&mut scene.viewer, &mut wire)?,
                [(1, reject_action(ActionId(body[3]), OnlineId(4))?.to_vec())]
            );
            refused(&mut scene, OWNER, body);
            let mut changed = CASES[1].0.to_vec();
            changed[3] = body[3];
            refused(&mut scene, OWNER, &changed);
            assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
        }
        assert!(scene.hub.items.pending.is_empty() && !scene.hub.windows.timed(OWNER));
        assert!(delivered(&mut witness)?.is_empty());
        assert!(Changes::load(&scene.db, 17)?.is_empty());
        assert_eq!(scene.saved()?.to_character()?, original);
        assert_eq!(scene.live().to_character()?, original);
        TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    }
    Ok(())
}

/// Invalid or stale actors cannot consume the real owner's reference or quota.
///
/// # Errors
///
/// Propagates setup, delivery or rejection encoding errors.
///
/// # Panics
///
/// Fails on any response to a forged or malformed action or a missing real refusal.
#[test]
fn object_action_actor() -> anyhow::Result<()> {
    for batch in CASES.chunks(4).chain(DOORS.chunks(4)) {
        let (mut scene, mut witness) = room()?;
        let mut wire = transport()?;
        for &(body, actor) in batch {
            refused(&mut scene, SessionId(999), body);
            let mut spoof = body.to_vec();
            spoof[actor + 1] = 8;
            refused(&mut scene, OWNER, &spoof);
            refused(&mut scene, OWNER, &body[..body.len() - 1]);
            assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
            refused(&mut scene, OWNER, body);
            assert_eq!(
                drain(&mut scene.viewer, &mut wire)?,
                [(1, reject_action(ActionId(body[3]), OnlineId(4))?.to_vec())]
            );
        }
        assert!(delivered(&mut witness)?.is_empty());
        TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    }
    Ok(())
}

/// An unsupported action cannot cancel or reject an active window or inventory ID.
///
/// # Errors
///
/// Propagates setup, action, packet or transport failures.
///
/// # Panics
///
/// Fails if the pending action loses its claim or receives a second reply.
#[test]
fn object_action_active_reference() -> anyhow::Result<()> {
    for window in [true, false] {
        let (mut scene, _witness) = room()?;
        let current = if window {
            timed_request()
        } else {
            scene.unequip()
        };
        scene.hub.dispatch(OWNER, &current)?;
        let mut wire = transport()?;
        assert_eq!(drain(&mut scene.viewer, &mut wire)?.len(), 1);
        for (body, _) in CASES.into_iter().chain(DOORS) {
            let mut conflict = body.to_vec();
            conflict[3] = current[3];
            refused(&mut scene, OWNER, &conflict);
        }
        assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
        assert_eq!(scene.hub.windows.timed(OWNER), window);
        assert_eq!(scene.hub.items.pending.contains_key(&OWNER), !window);
        TIMELINE.with_borrow(|v| assert!(matches!(v.as_slice(), [Notice::Started(_, _)])));
    }
    Ok(())
}
