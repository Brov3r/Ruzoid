//! Source-derived construction and fishing refusals on ordered channel one.

use super::*;

/// Constructs a primary-slot build request for `reference` with a network table.
fn building(reference: u8) -> Vec<u8> {
    let mut body = vec![0x86, 0, 123, reference, 1, 0, 0];
    body.extend([0; 12]);
    body.extend(b"\x01\x00\x01S\x00\x00\x00\x02");
    body.extend(b"\x01\x00\x04Type\x01\x00\x01T\x01\x00\x09Arguments");
    body.extend([4, 0, 0, 0, 0]);
    body
}

/// Constructs a single fishing start for `reference` with a synthetic rod and aim.
fn fishing(reference: u8) -> Vec<u8> {
    let mut body = vec![0x86, 0, 124, reference, 1, 0, 0, 1];
    body.extend(15_i32.to_be_bytes());
    for coordinate in POSITION {
        body.extend(coordinate.to_be_bytes());
    }
    body
}

/// Verifies a short private rejection with no script, object or item changes.
///
/// # Errors
///
/// Propagates fixture, delivery and persistence failures.
///
/// # Panics
///
/// Fails if a replay, cancellation or overlapping fishing reference elicits a reply.
#[test]
fn construction_rejects_once() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let before = scene.live().to_character()?;
    let request = building(255);
    scene.hub.dispatch(OWNER, &request)?;
    for invalid in [
        request,
        fishing(255),
        building(254),
        vec![0x86, 0, 123, 255, 0, 0, 0],
    ] {
        assert!(scene.hub.dispatch(OWNER, &invalid).is_err());
        scene.hub.decline_request(OWNER, &invalid);
    }
    let mut wire = transport()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, vec![0x86, 0, 123, 255, 0, 0, 4])]
    );
    assert_eq!(scene.live().to_character()?, before);
    assert_eq!(scene.saved()?.to_character()?, before);
    assert!(!scene.hub.items.has_pending(OWNER));
    Ok(())
}

/// Verifies that a fishing rejection retains only the checked start record.
///
/// # Errors
///
/// Propagates admission, dispatch and ordered delivery failures.
///
/// # Panics
///
/// Fails on a missing rod, incorrect aim, wrong online ID or duplicate response.
#[test]
fn fishing_rejection_preserves_start() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let request = fishing(1);
    scene.hub.dispatch(OWNER, &building(255))?;
    scene.hub.dispatch(OWNER, &request)?;
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    let mut expected = vec![0x86, 0, 124, 1, 0, 0, 4, 1];
    expected.extend(15_i32.to_be_bytes());
    for aim in POSITION {
        expected.extend(aim.to_be_bytes());
    }
    let mut wire = transport()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, vec![0x86, 0, 123, 255, 0, 0, 4]), (1, expected)]
    );
    assert_eq!(
        scene.hub.members[&OWNER].completed,
        [Some(ActionId(1)), None]
    );
    Ok(())
}

/// Rejects stale generations, other local slots, malformed starts and extra flags.
///
/// # Errors
///
/// Propagates fixture and transport failures.
///
/// # Panics
///
/// Fails if any rejected input consumes the reference or produces a reply.
#[test]
fn activity_refusal_requires_valid_primary_request() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    for body in [building(9), fishing(9)] {
        assert!(scene.hub.dispatch(SessionId(99), &body).is_err());
        for (offset, value) in [(3, 0), (4, 0), (6, 1)] {
            let mut bad = body.clone();
            bad[offset] = value;
            assert!(scene.hub.dispatch(OWNER, &bad).is_err());
        }
        assert!(scene.hub.dispatch(OWNER, &body[..body.len() - 1]).is_err());
        let mut extra = body;
        extra.push(0);
        assert!(scene.hub.dispatch(OWNER, &extra).is_err());
    }
    let mut flags = fishing(9);
    flags[7] = 17;
    assert!(scene.hub.dispatch(OWNER, &flags).is_err());
    assert_eq!(scene.hub.members[&OWNER].completed, [None, None]);
    let mut wire = transport()?;
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    scene.hub.dispatch(OWNER, &building(9))?;
    Ok(())
}

/// Protects both a timed inventory operation and a primary transfer.
///
/// # Errors
///
/// Propagates setup, inventory staging and transfer failures.
///
/// # Panics
///
/// Fails if a new or conflicting reference changes the current pending operation.
#[test]
fn activities_leave_transfers_and_timed_requests_intact() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    for transfer in [false, true] {
        if transfer {
            scene.commit()?;
            scene
                .hub
                .dispatch(OWNER, &Scene::transfer(scene.item, [1200, 3400, 0])?)?;
        }
        let pending = &scene.hub.items.pending[&OWNER];
        let reference = pending.reference.unwrap();
        assert_eq!(pending.transaction, transfer);
        let before = scene.hub.members[&OWNER].completed;
        for bad in [building(reference.0), fishing(reference.0), building(8)] {
            assert!(scene.hub.dispatch(OWNER, &bad).is_err());
            scene.hub.decline_request(OWNER, &bad);
        }
        assert_eq!(scene.hub.items.pending[&OWNER].reference, Some(reference));
        assert_eq!(scene.hub.members[&OWNER].completed, before);
    }
    Ok(())
}
