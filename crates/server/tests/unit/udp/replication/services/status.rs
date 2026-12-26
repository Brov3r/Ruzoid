//! Owner-only refresh cadence, cache invalidation and backpressure.

use super::*;
use protocol::vitals::{Snapshot, State};
use protocol::{
    character::{Clothing, Inventory},
    equipment::ApplyBandage,
};

/// Checks the intervals, ordered channels and per-generation destinations.
///
/// # Errors
///
/// Propagates creation, missing output and snapshot decoder failures.
///
/// # Panics
///
/// Fails if a private status is late, repeated, misaddressed or re-encoded.
#[test]
fn owner_status_cadence() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (_, mut alice) = member(&mut hub, "Alice", 0, 100.0)?;
    let (_, mut bob) = member(&mut hub, "Bob", 4, 101.0)?;
    let mut previous = Duration::ZERO;
    let mut health = None;
    for (millis, count) in [
        (499, 0),
        (500, 1),
        (1000, 4),
        (1500, 1),
        (2000, 5),
        (9520, 5),
    ] {
        let now = Duration::from_millis(millis);
        hub.owner_status(previous, now);
        previous = now;
        for (id, viewer) in [(0, &mut alice), (4, &mut bob)] {
            let rx = &mut viewer.delivery.rx;
            assert_eq!(rx.len(), count);
            for (packet, channel) in [(169, 14), (168, 12), (171, 13), (172, 11), (167, 10)]
                .into_iter()
                .take(count)
            {
                let message = rx.try_recv()?;
                assert_eq!(message.mode, Mode::Ordered(Channel(channel)));
                assert_eq!(message.body[2], packet);
                assert_eq!(Snapshot::decode(&message.body)?.player, OnlineId(id));
                if id == 0 && packet == 169 {
                    if let Some(first) = &health {
                        assert!(Arc::ptr_eq(first, &message.body));
                    } else {
                        health = Some(message.body);
                    }
                }
            }
        }
    }
    Ok(())
}

/// Checks that a live dressing blocks publication and restored vitals supersede the cache.
///
/// # Errors
///
/// Propagates fixture admission, treatment and survivor restore failures.
///
/// # Panics
///
/// Fails if busy owners receive status or if a restored owner loses XP,
/// panic, a dressing, body weight or the health of the injured limb.
#[test]
fn owner_status_after_dressing() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "Alice", 0, 100.0)?;
    let rx = &mut alice.delivery.rx;
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    let (_, mut defs) = crate::wardrobe::starter()?;
    defs.register_plain("RippedSheets", 3771, 100)?;
    for name in ["base:hemophobic", "base:overweight"] {
        request.traits.push(name);
        defs.traits.insert(name.to_owned(), Benefits::default());
    }
    let bytes = character::initial(&request, [100.0, 100.0, 0.0], &defs)?;
    let mut injured =
        Inventory::from_character(&bytes, &defs)?.with_window_wound(3, false, 16.0, 2.0)?;
    let body =
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/apply-bandage.bin");
    let apply = ApplyBandage::decode(body, OnlineId(0))?;
    injured.insert(Clothing::loot(apply.item, "RippedSheets", &defs)?)?;
    let treated = injured.with_rag(apply, 2.75)?;
    let initial = &mut hub
        .members
        .get_mut(&a)
        .unwrap()
        .inventory
        .as_mut()
        .unwrap()
        .1;
    *initial = injured;
    hub.owner_status(Duration::ZERO, Duration::from_secs(2));
    assert_eq!(rx.len(), 5);
    for _ in 0..4 {
        rx.try_recv()?;
    }
    let old = rx.try_recv()?.body;
    hub.dispatch(a, body)?;
    assert!(hub.items.has_pending(a));
    assert_eq!(rx.try_recv()?.body[2], 122);
    hub.owner_status(Duration::from_secs(2), Duration::from_secs(4));
    assert!(rx.is_empty());
    hub.cancel_item(a, Some(apply.action));
    assert!(!hub.items.has_pending(a));
    let saved = treated.to_character()?;
    hub.members
        .get_mut(&a)
        .unwrap()
        .inventory
        .as_mut()
        .unwrap()
        .1 = Inventory::from_character(&saved, &defs)?;
    hub.owner_status(Duration::from_secs(4), Duration::from_secs(6));
    assert_eq!(rx.len(), 5);
    assert_eq!(
        Snapshot::decode(&rx.try_recv()?.body)?.state,
        State::Health(treated.health())
    );
    let State::Stats {
        stats, nutrition, ..
    } = Snapshot::decode(&rx.try_recv()?.body)?.state
    else {
        panic!()
    };
    assert_eq!(stats[13], 50.0);
    assert_eq!(nutrition, [800.0, 0.0, 0.0, 0.0, 95.0]);
    assert_eq!(
        Snapshot::decode(&rx.try_recv()?.body)?.state,
        treated.entry_effects()?
    );
    let State::Xp(xp) = Snapshot::decode(&rx.try_recv()?.body)?.state else {
        panic!()
    };
    assert_eq!(xp, treated.experience()?);
    assert_eq!(xp.experience.last(), Some(&("Doctor".to_owned(), 1.25)));
    let current = rx.try_recv()?.body;
    assert!(!Arc::ptr_eq(&old, &current));
    let State::Damage(record) = Snapshot::decode(&current)?.state else {
        panic!()
    };
    assert_eq!(&record.parts, treated.body_parts());
    assert_eq!(record.parts[3].health, 90.0);
    assert_eq!(record.parts[3].bandage.as_ref().unwrap().life, 2.75);
    Ok(())
}

/// A dressing, optional stat delta and full damage update share one capacity check.
///
/// # Errors
///
/// Propagates fixture setup, treatment, encoding or delivery failures.
///
/// # Panics
///
/// Fails if the tick leaks a prefix or drops either reliable update.
#[test]
fn dressing_limb_backpressure() -> anyhow::Result<()> {
    let (mailbox, mut output) = Mailbox::pair();
    let (_, mut defs) = crate::wardrobe::starter()?;
    defs.register_plain("RippedSheets", 3771, 100)?;
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    request.traits.push("base:hemophobic");
    defs.traits
        .insert("base:hemophobic".into(), Benefits::default());
    let owner = OnlineId(0);
    let body =
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/apply-bandage.bin");
    let apply = ApplyBandage::decode(body, owner)?;
    let bytes = character::initial(&request, [100.0, 100.0, 0.0], &defs)?;
    let mut injured =
        Inventory::from_character(&bytes, &defs)?.with_window_wound(3, false, 16.0, 2.0)?;
    injured.insert(Clothing::loot(apply.item, "RippedSheets", &defs)?)?;
    let change = crate::udp::join::bandage::prepare(&injured, owner, apply)?;
    let action = Action::Bandage {
        reference: apply.action,
        item: apply.item,
        part: apply.part,
    };
    let send = || {
        mailbox.committed_result(
            &change.after,
            owner,
            &action,
            change.delta.clone().map(Body::from),
            change
                .messages
                .iter()
                .map(|(channel, body)| (*channel, Body::from(body.as_slice())))
                .collect(),
        )
    };
    let held = mailbox
        .tx
        .try_reserve_many(mailbox.tx.max_capacity() - change.messages.len() - 1)
        .map_err(|_| Error::Length)?;
    assert!(!send());
    assert!(output.rx.is_empty());
    drop(held);
    assert!(send());
    for id in [298_u16, 27] {
        let next = output.rx.try_recv()?;
        assert_eq!(next.mode, Mode::Reliable);
        assert_eq!(&next.body[1..3], &id.to_be_bytes());
    }
    for (channel, body) in change.messages {
        let next = output.rx.try_recv()?;
        assert_eq!(next.mode, Mode::Ordered(Channel(channel)));
        assert_eq!(&*next.body, &body);
    }
    assert!(output.rx.is_empty());
    Ok(())
}

/// A reliable delta and ordered action response share one capacity check.
///
/// # Errors
///
/// Propagates queue and validated stat projection errors.
///
/// # Panics
///
/// Fails on a partial batch, an ordered delta or an unordered action response.
#[test]
fn treatment_stat_delta_delivery() -> anyhow::Result<()> {
    let (mailbox, mut output) = Mailbox::pair();
    let delta: Body = Snapshot {
        player: OnlineId(4),
        state: State::StatsDelta {
            mask: 0x100,
            values: vec![0.25],
        },
    }
    .encode()?
    .into();
    let full = Body::from(
        include_bytes!("../../../../../../protocol/tests/fixtures/vitals/168-n33.bin").as_slice(),
    );
    let held = mailbox
        .tx
        .try_reserve_many(mailbox.tx.max_capacity() - 1)
        .map_err(|_| Error::Length)?;
    assert!(!mailbox.supplement(delta.clone(), vec![(12, full.clone())]));
    assert!(output.rx.is_empty());
    drop(held);
    assert!(mailbox.supplement(delta.clone(), vec![(12, full.clone())]));
    let first = output.rx.try_recv()?;
    assert_eq!(first.mode, Mode::Reliable);
    assert_eq!(first.body, delta);
    let second = output.rx.try_recv()?;
    assert_eq!(second.mode, Mode::Ordered(Channel(12)));
    assert_eq!(second.body, full);
    assert!(output.rx.is_empty());
    Ok(())
}

/// Returns the optional private movement report from a two-second batch.
///
/// # Errors
///
/// Propagates missing periodic messages for `viewer` after advancing `hub`
/// from the previous `second` boundary.
///
/// # Panics
///
/// Fails if a movement report is misrouted or an extra message is present.
fn movement(
    hub: &mut Hub,
    viewer: &mut crate::udp::replication::Viewer,
    second: u64,
) -> anyhow::Result<Option<Body>> {
    hub.owner_status(Duration::from_secs(second), Duration::from_secs(second + 2));
    let rx = &mut viewer.delivery.rx;
    for packet in [169, 168, 171, 172, 167] {
        assert_eq!(rx.try_recv()?.body[2], packet);
    }
    if rx.is_empty() {
        return Ok(None);
    }
    let message = rx.try_recv()?;
    assert_eq!(message.mode, Mode::Ordered(Channel(9)));
    assert_eq!(message.body[2], 170);
    assert!(rx.is_empty());
    Ok(Some(message.body))
}

/// Checks the N31 bytes and live footwear, glass, dressing and aim eligibility.
///
/// # Errors
///
/// Propagates creation, validated equipment changes, packet or delivery failures.
///
/// # Panics
///
/// Fails if a cached rate survives a shoe change or a foot wound loses its sign.
#[test]
fn owner_status_injury_rates() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "Alice", 4, 10770.5)?;
    let (_, mut defs) = crate::wardrobe::starter()?;
    defs.register_plain("RippedSheets", 3771, 100)?;
    let request = CreatePlayer::decode(include_bytes!(
        "../../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    let position = [10770.5, 10271.5, 0.0];
    let bytes = character::initial(&request, position, &defs)?;
    let mut player = Inventory::from_character(&bytes, &defs)?;
    let shoes = player
        .worn_items()
        .find(|item| item.garment().location == "base:shoes")
        .unwrap()
        .id();
    let actor = hub.members.get_mut(&a).unwrap();
    actor.position = position;
    actor.inventory.as_mut().unwrap().1 = player.clone();
    let initial = movement(&mut hub, &mut alice, 0)?.unwrap();
    assert_eq!(
        initial.as_ref(),
        include_bytes!("../../../../../../protocol/tests/fixtures/vitals/170-n31.bin")
    );
    let original = player.vitals_revision();
    player.set_worn(shoes, false)?;
    assert!(original.matches(&player));
    hub.members
        .get_mut(&a)
        .unwrap()
        .inventory
        .as_mut()
        .unwrap()
        .1 = player.clone();
    let State::Injuries([_, _, injury, walk, run]) =
        Snapshot::decode(&movement(&mut hub, &mut alice, 2)?.unwrap())?.state
    else {
        panic!()
    };
    assert_eq!(injury, 0.0);
    assert!((walk - 0.629).abs() < 0.00001 && (run - 0.5015).abs() < 0.00001);
    let mut wounded = player.with_foot_wound(16, 15.0, 3.8)?;
    hub.members
        .get_mut(&a)
        .unwrap()
        .inventory
        .as_mut()
        .unwrap()
        .1 = wounded.clone();
    let State::Injuries([_, _, injury, walk, run]) =
        Snapshot::decode(&movement(&mut hub, &mut alice, 4)?.unwrap())?.state
    else {
        panic!()
    };
    assert_eq!(injury, -2.0);
    assert!((walk - 0.74).abs() < 0.00001 && (run - (0.5015 - 2.0 / 1.5)).abs() < 0.00001);
    let mut apply = ApplyBandage::decode(
        include_bytes!("../../../../../../protocol/tests/fixtures/equipment/apply-bandage.bin"),
        OnlineId(0),
    )?;
    apply.part = 16;
    wounded.insert(Clothing::loot(apply.item, "RippedSheets", &defs)?)?;
    hub.members
        .get_mut(&a)
        .unwrap()
        .inventory
        .as_mut()
        .unwrap()
        .1 = wounded.with_rag(apply, 2.75)?;
    let State::Injuries([_, _, injury, _, _]) =
        Snapshot::decode(&movement(&mut hub, &mut alice, 6)?.unwrap())?.state
    else {
        panic!()
    };
    assert_eq!(injury, -0.85);
    let aim = Transition::decode(include_bytes!(
        "../../../../../../protocol/tests/fixtures/services/87-n447.bin"
    ))?
    .encode(OnlineId(4), position)?;
    hub.dispatch(a, &aim)?;
    assert!(movement(&mut hub, &mut alice, 8)?.is_none());
    Ok(())
}

/// Only verified floors and supported standing or walking loads receive rates.
///
/// # Errors
///
/// Propagates admission, item generation or delivery failures.
///
/// # Panics
///
/// Fails if an unverified surface or a bag produces a movement update.
#[test]
fn owner_status_rate_scope() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "Alice", 4, 10770.5)?;
    let mut second = 0;
    for (position, expected) in [
        ([10767.5, 10276.5, 0.0], true),
        ([11308.5, 6671.5, 0.0], true),
        ([7976.5, 11402.5, 0.0], true),
        ([5739.5, 5258.5, 0.0], true),
        ([10767.5, 10248.5, 0.0], false),
        ([10770.5, 10271.5, 1.0], false),
        ([7979.5, 11400.5, 0.0], false),
    ] {
        hub.members.get_mut(&a).unwrap().position = position;
        assert_eq!(movement(&mut hub, &mut alice, second)?.is_some(), expected);
        second += 2;
    }
    let actor = hub.members.get_mut(&a).unwrap();
    actor.position = [10770.5, 10271.5, 0.0];
    actor.running = true;
    assert!(movement(&mut hub, &mut alice, second)?.is_none());
    let actor = hub.members.get_mut(&a).unwrap();
    actor.running = false;
    let mut defs = Definitions::default();
    defs.clothing.insert(
        "Bag_Schoolbag".into(),
        (43, "Bag_SchoolBag".into(), "base:back".into()),
    );
    actor
        .inventory
        .as_mut()
        .unwrap()
        .1
        .insert(Clothing::schoolbag(
            protocol::equipment::ItemId(8834),
            &defs,
        )?)?;
    assert!(movement(&mut hub, &mut alice, second + 2)?.is_none());
    Ok(())
}

/// Exercises a busy queue and the pre-departure closed session state.
///
/// # Errors
///
/// Propagates admission and reservation failures.
///
/// # Panics
///
/// Fails if a status bypasses pending output or a detached generation.
#[test]
fn owner_status_backpressure() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "Alice", 0, 100.0)?;
    let tx = hub.members[&a].mailbox.tx.clone();
    let held = tx.try_reserve().map_err(|_| Error::Length)?;
    hub.owner_status(Duration::ZERO, Duration::from_secs(2));
    assert!(alice.delivery.rx.is_empty());
    drop(held);
    hub.members.get_mut(&a).unwrap().changes = None;
    hub.owner_status(Duration::from_secs(2), Duration::from_secs(4));
    assert!(alice.delivery.rx.is_empty());
    Ok(())
}
