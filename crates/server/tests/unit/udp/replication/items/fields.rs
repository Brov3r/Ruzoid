//! Private reconciliation of stale supply reports against a saved inventory.

use super::*;

/// Returns a character with one saved saw and its matching primary-slot report.
///
/// # Errors
///
/// Propagates setup, database and character restoration failures.
///
/// # Panics
///
/// Requires the test scene to provide a current owner.
fn supplied() -> anyhow::Result<(Scene, Vec<u8>)> {
    let mut scene = Scene::new()?;
    let definitions = crate::test_registry::registry().definitions.clone();
    scene
        .definitions
        .register_plain_with_condition("CrudeSaw", 1306, 1000, 5)?;
    let mut next = scene.live().clone();
    next.insert(Clothing::loot(ItemId(700), "CrudeSaw", &definitions)?)?;
    let previous = scene.live().to_character()?;
    profiles::save_inventory(
        &mut scene.db,
        PlayerId(1),
        17,
        &previous,
        &next.to_character()?,
        None,
    )?;
    let saved = scene.saved()?;
    scene.hub.members.get_mut(&OWNER).unwrap().inventory = Some((PlayerId(1), saved));
    scene.hub.items.definitions = Some(definitions);
    let mut report = vec![0x86, 0, 149, 0, 0, 7, 0, 0, 0, 0, 2, 188];
    for value in [5_i32, 0, -1, 1, 0, 0] {
        report.extend(value.to_be_bytes());
    }
    report.extend([0; 14]);
    report.extend(0xff00_0000_u32.to_be_bytes());
    report.extend([0; 8]);
    report.extend(1_f32.to_be_bytes());
    report.extend([0; 6]);
    report.extend((-1_i32).to_be_bytes());
    report.extend([0; 10]);
    Ok((scene, report))
}

/// Sends one fresh, reliable correction to the owner without persisting the report.
///
/// # Errors
///
/// Propagates setup, dispatch, transport and database failures.
///
/// # Panics
///
/// Fails on a receipt for a matching report, disclosure, state change or wrong fields.
#[test]
fn owner_only_correction() -> anyhow::Result<()> {
    let (mut scene, report) = supplied()?;
    let peer = SessionId(20);
    let mut other = second(&mut scene, peer)?;
    let original = scene.saved()?.to_character()?;
    let mut wire = transport()?;
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |_, _| panic!("observation cannot propose a mutation"));
    scene.hub.dispatch(OWNER, &report)?;
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    let mut forged = report.clone();
    forged[15] = 100;
    forged[27] = 99;
    forged[62..66].copy_from_slice(&0_f32.to_be_bytes());
    forged[82] = 1;
    assert!(scene.hub.dispatch(peer, &forged).is_err());
    scene.hub.dispatch(OWNER, &forged)?;
    let mut out = vec![];
    let viewer = &mut scene.viewer;
    assert_eq!(
        viewer
            .delivery
            .poll(&viewer.tracks, &mut wire, &mut out, 16)?,
        1
    );
    let Datagram::Data { records, .. } = Datagram::decode(&out[0])? else {
        panic!("missing correction")
    };
    assert_eq!(records.len(), 1);
    assert!(matches!(records[0].delivery, Delivery::Reliable(_)));
    let mut expected = report;
    expected[4] = 4;
    expected[7] = 4;
    assert_eq!(records[0].body, expected);
    assert!(drain(&mut other, &mut transport()?)?.is_empty());
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(scene.saved()?.to_character()?, original);
    assert_eq!(scene.live().to_character()?, original);
    Ok(())
}

/// Rejects stale sessions, incompatible records and changes during a pending write.
///
/// # Errors
///
/// Propagates setup, action validation and transport failures.
///
/// # Panics
///
/// Fails on a fabricated reply or an interrupted inventory action.
#[test]
fn no_stale_projection() -> anyhow::Result<()> {
    let (mut scene, mut report) = supplied()?;
    let mut wire = transport()?;
    report[15] = 99;
    assert!(scene.hub.dispatch(SessionId(13), &report).is_err());
    assert!(
        scene
            .hub
            .dispatch(
                OWNER,
                include_bytes!("../../../../../../protocol/tests/fixtures/equipment/fields.bin")
            )
            .is_err()
    );
    let mut wrong = report.clone();
    wrong[8..12].copy_from_slice(&scene.item.0.to_be_bytes());
    assert!(scene.hub.dispatch(OWNER, &wrong).is_err());
    wrong = report.clone();
    wrong[7] = 1;
    assert!(scene.hub.dispatch(OWNER, &wrong).is_err());
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    assert_eq!(drain(&mut scene.viewer, &mut wire)?.len(), 1);
    assert!(scene.hub.dispatch(OWNER, &report).is_err());
    assert!(scene.hub.items.has_pending(OWNER));
    scene.hub.cancel_item(OWNER, None);
    scene.hub.members.get_mut(&OWNER).unwrap().changes = None;
    assert!(scene.hub.dispatch(OWNER, &report).is_err());
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    Ok(())
}
