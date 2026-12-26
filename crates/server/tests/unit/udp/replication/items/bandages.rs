//! Atomic self-treatment on an injured character with one clean rag.

use super::{
    craft_tests::{INPUT, supplied},
    *,
};
use crate::events::Decision;
use protocol::movement::Motion;

/// Supplies the real request for a freshly scratched right forearm.
///
/// # Errors
///
/// Propagates catalog, injury or character persistence errors.
///
/// # Panics
///
/// Requires the captured player references and the admitted inventory.
fn injured() -> anyhow::Result<(Scene, Vec<u8>)> {
    let mut scene = supplied("RippedSheets")?;
    let wounded = scene.live().with_window_wound(3, false, 16.0, 2.0)?;
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1",
        [wounded.to_character()?],
    )?;
    scene.hub.members.get_mut(&OWNER).unwrap().inventory = Some((PlayerId(1), wounded));
    let mut body = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/apply-bandage.bin"
    ))
    .to_vec();
    for offset in [42, 60, 90] {
        body[offset..offset + 2].copy_from_slice(&4_i16.to_be_bytes());
    }
    body[74..78].copy_from_slice(&INPUT.0.to_be_bytes());
    Ok((scene, body))
}

/// Rebinds the captured removal to this test's actor and a fresh `reference`.
///
/// # Panics
///
/// Requires the original 99-byte primary-player envelope.
fn removal(reference: u8) -> Vec<u8> {
    let mut body = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/equipment/remove-bandage.bin"
    ))
    .to_vec();
    for offset in [42, 60, 83] {
        body[offset..offset + 2].copy_from_slice(&4_i16.to_be_bytes());
    }
    body[3] = reference;
    body
}

/// Verifies private reliable body deltas alongside complete ordered corrections.
///
/// # Errors
///
/// Propagates valid treatment, storage and delivery failures.
///
/// # Panics
///
/// Fails on an early delivery, repeated delta, unsupported identity or lost
/// scratch correction. The expected mask bytes derive from the client script.
#[test]
fn dressing_limb_delivery() -> anyhow::Result<()> {
    use protocol::reference::{Direction, validate};
    let (mut scene, apply) = injured()?;
    assert!(scene.live().sync_dressing(OnlineId(4), 3).is_err());
    for (request, covered) in [(apply, true), (removal(4), false)] {
        let mut session = transport()?;
        scene.hub.dispatch(OWNER, &request)?;
        assert_eq!(drain(&mut scene.viewer, &mut session)?.len(), 1);
        scene.commit()?;
        assert!(scene.hub.dispatch(OWNER, &request).is_err());
        let saved = scene.saved()?;
        let part = &saved.body_parts()[3];
        let mut expected = vec![0x86, 1, 42, 0, 4, 3, 0, 0, 0, 0xc0, 1, 0x96, 0x6b, 0x8e];
        expected.extend([u8::from(covered), 0, u8::from(!covered), 0, 0, 0]);
        let life = if covered {
            part.bandage.as_ref().unwrap().life
        } else {
            0.0
        };
        expected.extend(life.to_be_bytes());
        expected.extend([0; 5]);
        expected.extend(2.0_f32.to_be_bytes());
        expected.extend([0; 8]);
        if covered {
            expected.extend([0, 17]);
            expected.extend(b"Base.RippedSheets");
        } else {
            expected.extend([0, 0]);
        }
        expected.extend([0; 6]);
        assert_eq!(expected.len(), if covered { 66 } else { 49 });
        assert_eq!(part.injuries[2], !covered);
        assert!(saved.sync_dressing(OnlineId(-1), 3).is_err());
        assert!(saved.sync_dressing(OnlineId(4), 17).is_err());
        let mut out = Vec::new();
        scene
            .viewer
            .delivery
            .poll(&scene.viewer.tracks, &mut session, &mut out, 16)?;
        let mut updates = Vec::new();
        let mut complete = 0;
        for datagram in out {
            let Datagram::Data { records, .. } = Datagram::decode(&datagram)? else {
                panic!("expected data")
            };
            for record in records {
                match record.delivery {
                    Delivery::Reliable(_) => {
                        assert!(record.fragment.is_none());
                        updates.push(record.body.to_vec());
                    }
                    Delivery::Ordered { order, .. } => {
                        if order.channel.0 == 10
                            && record.fragment.is_none_or(|part| part.index == 0)
                        {
                            assert!(record.body.starts_with(&[0x86, 0, 167, 0, 4]));
                            complete += 1;
                        }
                    }
                    _ => panic!("unexpected medical delivery"),
                }
            }
        }
        assert_eq!(complete, 1);
        assert_eq!(updates, [expected.clone()]);
        assert!(validate(&expected, Direction::Server).is_ok());
        for length in 0..expected.len() {
            assert!(validate(&expected[..length], Direction::Server).is_err());
        }
        expected.push(0);
        assert!(validate(&expected, Direction::Server).is_err());
    }
    Ok(())
}

/// Repeated removal and application conserve the rag and can award practice only once.
///
/// # Errors
///
/// Propagates fixture, transaction or character validation failures.
///
/// # Panics
///
/// Fails on replay, a missing reservation, extra experience or an incorrect correction.
#[test]
fn bandage_remove_and_reapply() -> anyhow::Result<()> {
    let (mut scene, mut apply) = injured()?;
    scene.hub.dispatch(OWNER, &apply)?;
    scene.commit()?;
    let trained = scene.saved()?.experience()?;
    let count = scene.live().items().len();
    let remove = removal(4);
    scene.hub.dispatch(OWNER, &remove)?;
    let pending = &scene.hub.items.pending[&OWNER];
    let Action::RemoveBandage { item, part: 3, .. } = pending.event.action else {
        panic!("missing removal")
    };
    let Replies::Treatment(batch) = &pending.replies else {
        panic!("missing private corrections")
    };
    assert_eq!(
        batch
            .iter()
            .map(|(channel, b)| (*channel, b[2]))
            .collect::<Vec<_>>(),
        [(1, 125), (10, 167), (1, 122)]
    );
    assert!(scene.saved()?.body_parts()[3].bandage.is_some());
    assert!(scene.hub.dispatch(OWNER, &remove).is_err());
    scene.commit()?;
    let exposed = scene.saved()?;
    assert!(exposed.body_parts()[3].bandage.is_none());
    assert!(exposed.body_parts()[3].conditions[0]);
    assert_eq!(exposed.items().len(), count + 1);
    assert_eq!(
        exposed.get(item).unwrap().garment().kind,
        "Base.RippedSheets"
    );
    assert_eq!(exposed.experience()?, trained);
    assert!(scene.hub.dispatch(OWNER, &remove).is_err());
    scene.hub.dispatch(OWNER, &removal(5))?;
    assert!(scene.hub.items.pending.is_empty());
    apply[3] = 6;
    apply[74..78].copy_from_slice(&item.0.to_be_bytes());
    scene.hub.dispatch(OWNER, &apply)?;
    scene.commit()?;
    assert_eq!(scene.saved()?.experience()?, trained);
    assert!(scene.live().body_parts()[3].bandage.is_some());
    assert_eq!(scene.live().items().len(), count);
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.iter().filter(|n| matches!(n, Notice::Applied(_))).count(),
            3
        )
    });
    Ok(())
}

/// A cancellation or a database conflict must leave the original dressing attached.
///
/// # Errors
///
/// Propagates fixture, queue and storage errors.
///
/// # Panics
///
/// Fails on a duplicate transition or a partially returned rag.
#[test]
fn bandage_remove_rollback() -> anyhow::Result<()> {
    let (mut scene, apply) = injured()?;
    scene.hub.dispatch(OWNER, &apply)?;
    scene.commit()?;
    let before = scene.saved()?.to_character()?;
    scene.hub.dispatch(OWNER, &removal(4))?;
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(4)).encode()?)?;
    assert!(scene.hub.dispatch(OWNER, &removal(4)).is_err());
    assert_eq!(scene.saved()?.to_character()?, before);
    scene.hub.dispatch(OWNER, &removal(5))?;
    scene.db.execute_batch(
        "CREATE TEMP TRIGGER denied BEFORE INSERT ON inventory_ids
        BEGIN SELECT RAISE(ABORT,'reservation failure'); END;",
    )?;
    scene.commit()?;
    assert_eq!(scene.saved()?.to_character()?, before);
    TIMELINE.with_borrow(|v| assert!(matches!(v.last(), Some(Notice::Rejected(_)))));
    Ok(())
}

/// A policy change and one durable treatment survive a resend and reload.
///
/// # Errors
///
/// Propagates dispatch, delivery and storage errors.
///
/// # Panics
///
/// Fails on duplicate decisions, premature changes or an incomplete treatment.
#[test]
fn bandage_commit() -> anyhow::Result<()> {
    let (mut scene, body) = injured()?;
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(2, |event, edit| {
            assert!(matches!(
                event.action,
                Action::Bandage {
                    reference: ActionId(3),
                    item: INPUT,
                    part: 3
                }
            ));
            let Edit::Duration(duration) = edit else {
                panic!("expected duration")
            };
            **duration = Duration::from_millis(650);
            Decision::Allow
        });
    let mut session = transport()?;
    let xp = scene.live().experience()?;
    scene.hub.dispatch(OWNER, &body)?;
    let accept = Packet::TimedResult {
        action: ActionId(3),
        player: OnlineId(4),
        duration: Some(650),
    };
    assert_eq!(
        drain(&mut scene.viewer, &mut session)?,
        [(1, accept.encode()?)]
    );
    assert!(scene.hub.dispatch(OWNER, &body).is_err());
    assert!(scene.hub.dispatch(OWNER, &scene.unequip()).is_err());
    assert!(scene.live().body_parts()[3].conditions[0]);
    assert!(scene.saved()?.get(INPUT).is_some());
    let Replies::Treatment(batch) = &scene.hub.items.pending[&OWNER].replies else {
        panic!("missing private corrections")
    };
    let order: Vec<_> = batch.iter().map(|(channel, b)| (*channel, b[2])).collect();
    assert!(order.starts_with(&[(1, 126), (10, 167), (11, 172)]));
    assert_eq!(order.last(), Some(&(1, 122)));
    scene.commit()?;
    assert!(!scene.saved()?.body_parts()[3].conditions[0]);
    assert!(scene.live().get(INPUT).is_none());
    assert_ne!(scene.saved()?.experience()?, xp);
    assert!(scene.hub.dispatch(OWNER, &body).is_err());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [Notice::Started(_, _), Notice::Applied(_)]
        ))
    });
    Ok(())
}

/// Cancellation, a running movement report and a session departure release the rag.
///
/// # Errors
///
/// Propagates fixture decoding, dispatch or database errors.
///
/// # Panics
///
/// Fails if an interruption authorizes a second action or mutates a save.
#[test]
fn bandage_interruptions() -> anyhow::Result<()> {
    for interruption in 0..3 {
        let (mut scene, body) = injured()?;
        let original = scene.saved()?.to_character()?;
        scene.hub.dispatch(OWNER, &body)?;
        match interruption {
            0 => scene
                .hub
                .dispatch(OWNER, &Packet::Cancel(ActionId(3)).encode()?)?,
            1 => {
                let mut motion = *include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../protocol/tests/fixtures/movement-idle.bin"
                ));
                scene.hub.update(OWNER, Motion::decode(&motion)?);
                assert!(scene.hub.items.pending.contains_key(&OWNER));
                motion[32] |= 8;
                scene.hub.update(OWNER, Motion::decode(&motion)?);
            }
            _ => scene.hub.leave(OWNER),
        }
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
        assert!(scene.hub.items.pending.is_empty());
        assert_eq!(scene.saved()?.to_character()?, original);
        TIMELINE.with_borrow(|v| {
            assert_eq!(
                v.iter()
                    .filter(|n| matches!(n, Notice::Cancelled(_) | Notice::Rejected(_)))
                    .count(),
                1
            )
        });
    }
    Ok(())
}

/// Vetoes, invalid durations and a failed write cannot publish success or consume the rag.
///
/// # Errors
///
/// Propagates fixture, transaction setup and delivery errors.
///
/// # Panics
///
/// Fails if the event, submission count, owner messages or save differ.
#[test]
fn bandage_rejection() -> anyhow::Result<()> {
    for failure in 0..3 {
        let (mut scene, body) = injured()?;
        let before = scene.saved()?.to_character()?;
        let handlers = Arc::get_mut(&mut scene.hub.events).unwrap();
        match failure {
            0 => handlers.before(0, |_, _| Decision::Cancel),
            1 => handlers.before(0, |_, edit| {
                if let Edit::Duration(duration) = edit {
                    **duration = Duration::ZERO;
                }
                Decision::Allow
            }),
            _ => {}
        }
        scene.hub.dispatch(OWNER, &body)?;
        if failure == 2 {
            scene.db.execute_batch(
                "CREATE TRIGGER blocked BEFORE UPDATE ON characters
             BEGIN SELECT RAISE(ABORT, 'treatment write failure'); END;",
            )?;
            scene.commit()?;
        }
        assert!(scene.hub.items.pending.is_empty());
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
        assert_eq!(scene.saved()?.to_character()?, before);
        assert_eq!(scene.live().to_character()?, before);
        let replies = drain(&mut scene.viewer, &mut transport()?)?;
        assert_eq!(replies.len(), 1 + usize::from(failure == 2));
        assert_eq!(
            replies.last().unwrap().1,
            reject_action(ActionId(3), OnlineId(4))?
        );
        TIMELINE.with_borrow(|v| {
            assert_eq!(
                v.iter()
                    .filter(|n| matches!(n, Notice::Cancelled(_) | Notice::Rejected(_)))
                    .count(),
                1
            )
        });
    }
    Ok(())
}
