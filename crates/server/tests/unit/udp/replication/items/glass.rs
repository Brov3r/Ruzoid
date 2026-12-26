//! Ground glass contact, footwear, dressing interruption and durable damage.

use super::{
    craft_tests::{INPUT, supplied},
    *,
};
use crate::{events::Decision, udp::replication::windows::Changes};
use protocol::{
    movement::Motion,
    vitals::{Snapshot, State},
};

/// Source-derived primary slot report with no target or injury data.
const STEP: &[u8] = &[0x86, 0, 175, 0, 0];

/// Real ground tile on the far side of the known north-facing pane.
const LANDING: Square = Square {
    x: 10767,
    y: 10276,
    z: 0,
};

/// Creates the active reset with a verified glass landing and one rag.
///
/// # Errors
///
/// Propagates fixture admission, missing map data or storage failures.
fn room() -> anyhow::Result<Scene> {
    let mut scene = supplied("RippedSheets")?;
    crate::bootstrap::restore(&scene.db)?;
    scene.db.execute("UPDATE world_state SET seed=17", [])?;
    Changes::load(&scene.db, 17)?;
    scene.db.execute(
        "INSERT INTO smashed_windows(reset_id,x,y,glass_x,glass_y)
         VALUES(17,10767,10277,10767,10276)",
        [],
    )?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    walk(&mut scene, 10275.5)?;
    Ok(scene)
}

/// Repositions the accepted motion fixture at ordinate `y` in `scene`.
///
/// # Errors
///
/// Propagates an incompatible on-foot fixture.
fn walk(scene: &mut Scene, y: f32) -> anyhow::Result<()> {
    let mut body = *include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/movement-idle.bin"
    ));
    body[6..10].copy_from_slice(&10767.5f32.to_be_bytes());
    body[10..14].copy_from_slice(&y.to_be_bytes());
    body[14..18].copy_from_slice(&0.0f32.to_be_bytes());
    scene.hub.update(OWNER, Motion::decode(&body)?);
    Ok(())
}

/// Removes only the worn shoes in `scene`, leaving the socks on.
///
/// # Errors
///
/// Propagates an invalid equipment change or failed character update.
///
/// # Panics
///
/// Requires the original editor shoes and admitted owner.
fn barefoot(scene: &mut Scene) -> anyhow::Result<()> {
    let shoes = scene
        .live()
        .worn_items()
        .find(|item| item.garment().location == "base:shoes")
        .unwrap()
        .id();
    let player = scene.hub.members.get_mut(&OWNER).unwrap();
    let inventory = &mut player.inventory.as_mut().unwrap().1;
    inventory.set_worn(shoes, false)?;
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1",
        [inventory.to_character()?],
    )?;
    Ok(())
}

/// Checks that only feet on the committed basement floor can contact its glass.
///
/// # Errors
///
/// Propagates character setup or storage errors.
///
/// # Panics
///
/// Fails if contact ignores the signed elevation or the owner's footwear.
#[test]
fn basement_contact_respects_floor_and_footwear() -> anyhow::Result<()> {
    let mut scene = room()?;
    scene.db.execute(
        "INSERT INTO level_window_impacts(reset_id,x,y,z,object_index,reversed,target_x,target_y,clear)
         VALUES(17,772,9775,-1,1,0,772,9774,1)", [])?;
    scene.hub.windows = Changes::load(&scene.db, 17)?;
    let owner = scene.hub.members.get_mut(&OWNER).unwrap();
    owner.position = [772.5, 9774.5, -1.0];
    assert_eq!(
        super::super::glass::contact(owner, &scene.hub.windows),
        None
    );
    barefoot(&mut scene)?;
    let owner = scene.hub.members.get_mut(&OWNER).unwrap();
    let landing = Square {
        x: 772,
        y: 9774,
        z: -1,
    };
    assert_eq!(
        super::super::glass::contact(owner, &scene.hub.windows),
        Some(landing)
    );
    owner.position[2] = 0.0;
    assert_eq!(
        super::super::glass::contact(owner, &scene.hub.windows),
        None
    );
    Ok(())
}

/// Source-derived ID 175 on a real landing produces a private shard wound exactly once.
///
/// # Errors
///
/// Propagates fixture, transaction, dispatch or body decoder failures.
///
/// # Panics
///
/// Fails on an unauthorized selection, early publication, wrong channel,
/// extra health loss, missing glass or duplicate outcome.
#[test]
fn glass_step_requires_entry_and_commits_once() -> anyhow::Result<()> {
    let mut scene = room()?;
    let intact = scene.live().body_parts().clone();
    walk(&mut scene, 10276.1)?;
    scene.hub.dispatch(OWNER, STEP)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    barefoot(&mut scene)?;
    scene.hub.dispatch(OWNER, STEP)?;
    walk(&mut scene, 10275.5)?;
    scene.hub.dispatch(OWNER, STEP)?;
    walk(&mut scene, 10276.2)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    assert_eq!(scene.saved()?.body_parts(), &intact);
    for bad in [
        &STEP[..4],
        &[0x86, 0, 175, 0, 1][..],
        &[0x86, 0, 175, 0, 0, 0][..],
    ] {
        assert!(scene.hub.dispatch(OWNER, bad).is_err());
    }
    assert!(scene.hub.dispatch(SessionId(100), STEP).is_err());
    scene.hub.dispatch(OWNER, STEP)?;
    let pending = &scene.hub.items.pending[&OWNER];
    let Action::StepOnGlass { square, part } = pending.event.action else {
        panic!()
    };
    assert_eq!(square, LANDING);
    assert!(matches!(part, 15 | 16));
    let Replies::Treatment(batch) = &pending.replies else {
        panic!()
    };
    let [(10, damage)] = batch.as_slice() else {
        panic!()
    };
    let report = Snapshot::decode(damage)?;
    assert_eq!(report.player, OnlineId(4));
    let State::Damage(record) = report.state else {
        panic!()
    };
    let foot = &record.parts[usize::from(part)];
    assert_eq!(foot.health, 100.0);
    assert_eq!(foot.conditions, [true, true, false, false]);
    assert!(foot.stitches[0]);
    let deep = foot.symptoms[6];
    assert!((15.0..20.0).contains(&deep));
    assert!(((deep * 0.7 + 5.0) * 0.2..(deep + 10.0) * 0.2).contains(&foot.symptoms[3]));
    assert_eq!(scene.live().body_parts(), &intact);
    scene.hub.dispatch(OWNER, STEP)?;
    scene.commit()?;
    walk(&mut scene, 10276.8)?;
    scene.hub.dispatch(OWNER, STEP)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    assert_eq!(scene.saved()?.body_parts(), &record.parts);
    assert_eq!(
        record
            .parts
            .iter()
            .zip(intact)
            .filter(|(a, b)| *a != b)
            .count(),
        1
    );
    TIMELINE.with_borrow(|v| assert!(matches!(v.as_slice(), [Notice::Applied(_)])));
    Ok(())
}

/// Walking away retires unsubmitted impacts and a missing landing aborts the write.
///
/// # Errors
///
/// Propagates setup, validation, storage or delivery errors.
///
/// # Panics
///
/// Fails on a stale injury, a false success or a second decision for a veto.
#[test]
fn glass_step_contact_failure_and_veto() -> anyhow::Result<()> {
    let mut scene = room()?;
    barefoot(&mut scene)?;
    let intact = scene.live().to_character()?;
    walk(&mut scene, 10276.1)?;
    scene.hub.dispatch(OWNER, STEP)?;
    walk(&mut scene, 10275.9)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    scene.hub.dispatch(OWNER, STEP)?;
    walk(&mut scene, 10276.2)?;
    scene.hub.dispatch(OWNER, STEP)?;
    scene
        .db
        .execute("UPDATE smashed_windows SET reset_id=19", [])?;
    scene.commit()?;
    assert_eq!(scene.saved()?.to_character()?, intact);
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    walk(&mut scene, 10275.8)?;
    walk(&mut scene, 10276.4)?;
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |event, edit| {
            assert!(matches!(event.action, Action::StepOnGlass { .. }));
            assert!(matches!(edit, Edit::None));
            Decision::Cancel
        });
    scene.hub.dispatch(OWNER, STEP)?;
    scene.hub.dispatch(OWNER, STEP)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    assert_eq!(scene.live().to_character()?, intact);
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [
                Notice::Cancelled(_),
                Notice::Rejected(_),
                Notice::Cancelled(_)
            ]
        ))
    });
    Ok(())
}

/// A report cannot displace an existing shard or select an unsupported limb.
///
/// # Errors
///
/// Propagates fixture admission, bare-foot setup and contact failures.
///
/// # Panics
///
/// Requires an admitted actor. Fails if footwear or existing wounds can be bypassed.
#[test]
fn glass_step_preserves_old_wounds() -> anyhow::Result<()> {
    let mut scene = room()?;
    assert!(scene.live().with_foot_wound(15, 16.0, 3.8).is_err());
    barefoot(&mut scene)?;
    let player = scene.hub.members.get_mut(&OWNER).unwrap();
    let inventory = &mut player.inventory.as_mut().unwrap().1;
    assert!(inventory.with_foot_wound(14, 16.0, 3.8).is_err());
    assert!(inventory.with_foot_wound(15, 16.0, 1.0).is_err());
    assert!(inventory.with_window_wound(15, true, 16.0, 3.8).is_err());
    *inventory = inventory
        .with_foot_wound(15, 16.0, 3.8)?
        .with_foot_wound(16, 17.0, 4.0)?;
    let saved = inventory.to_character()?;
    walk(&mut scene, 10276.3)?;
    scene.hub.dispatch(OWNER, STEP)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    assert_eq!(scene.live().to_character()?, saved);
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    Ok(())
}

/// Walking interrupts treatment of a bare foot, then a completed dressing survives reload.
///
/// # Errors
///
/// Propagates fixture, motion, self-treatment and storage failures.
///
/// # Panics
///
/// Fails if an interrupted action consumes the rag or loses the shard or Doctor XP.
#[test]
fn glass_step_treatment_and_motion() -> anyhow::Result<()> {
    let mut scene = room()?;
    barefoot(&mut scene)?;
    walk(&mut scene, 10276.5)?;
    scene.hub.dispatch(OWNER, STEP)?;
    scene.commit()?;
    let index = scene
        .live()
        .body_parts()
        .iter()
        .position(|p| p.stitches[0])
        .unwrap();
    let mut apply = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/apply-bandage.bin"
    ))
    .to_vec();
    for offset in [42, 60, 90] {
        apply[offset..offset + 2].copy_from_slice(&4i16.to_be_bytes());
    }
    apply[74..78].copy_from_slice(&INPUT.0.to_be_bytes());
    apply[93..97].copy_from_slice(&i32::try_from(index)?.to_be_bytes());
    scene.hub.dispatch(OWNER, &apply)?;
    assert!(scene.hub.items.has_pending(OWNER));
    walk(&mut scene, 10276.4)?;
    assert!(!scene.hub.items.has_pending(OWNER));
    assert!(scene.saved()?.get(INPUT).is_some());
    apply[3] = 4;
    scene.hub.dispatch(OWNER, &apply)?;
    scene.commit()?;
    let saved = scene.saved()?;
    assert!(saved.get(INPUT).is_none());
    assert!(saved.body_parts()[index].bandage.is_some());
    assert!(saved.body_parts()[index].stitches[0]);
    assert_eq!(
        saved.experience()?.experience.last(),
        Some(&("Doctor".to_owned(), 1.25))
    );
    Ok(())
}
