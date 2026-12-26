//! Survivor disclosure policy, observer scoping and replay checks.

use super::*;
use crate::events::{Decision, EventManager};
use protocol::connect::RemotePerks;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Requests the online survivor with ID 4 from slot zero.
const ASK: &[u8] = &[0x86, 0, 35, 0, 0, 0, 4];
/// Accepts the request of online player zero from slot zero.
const ACCEPT: &[u8] = &[0x86, 0, 36, 0, 0, 0, 0];
/// Source-derived decline of player zero's invitation by the primary slot.
const DECLINE: &[u8] = &[0x86, 0, 37, 0, 0, 0, 0];
/// Starts inspecting the player with ID 4.
const START: &[u8] = &[0x86, 0, 24, 0, 0, 0, 0, 4];
/// Stops inspecting the player with ID 4.
const STOP: &[u8] = &[0x86, 0, 24, 1, 0, 0, 0, 4];
/// Counts successful one-use inspection decisions in the consent test.
static READS: AtomicUsize = AtomicUsize::new(0);
/// Counts denied decisions in the policy test.
static DENIED: AtomicUsize = AtomicUsize::new(0);

/// Declining a genuine pair clears only that invitation exactly once.
///
/// # Errors
///
/// Propagates setup, request and decline errors.
///
/// # Panics
///
/// Fails on a duplicate event, disclosure, stale acceptance or changed consent.
#[test]
fn medical_decline_consumes_once() -> anyhow::Result<()> {
    /// Applied declines for this test only.
    static APPLIED: AtomicUsize = AtomicUsize::new(0);
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let (c, third) = member(&mut hub, "C", 8, 102.0)?;
    let independent = Some((c, Instant::now() + Duration::from_secs(30)));
    hub.members.get_mut(&a).unwrap().mailbox.consent = independent;
    hub.dispatch(a, ASK)?;
    bob.delivery.rx.try_recv()?;
    Arc::get_mut(&mut hub.events).unwrap().observe(|notice| {
        assert!(matches!(
            notice,
            Outcome::Applied(Event {
                session: SessionId(104),
                action: Action::MedicalDecline(SessionId(100)),
            })
        ));
        APPLIED.fetch_add(1, Ordering::Relaxed);
    });
    hub.dispatch(b, DECLINE)?;
    assert!(hub.members[&b].mailbox.invitation.is_none());
    assert_eq!(hub.members[&a].mailbox.consent, independent);
    assert!(hub.dispatch(b, DECLINE).is_err());
    assert!(hub.dispatch(b, ACCEPT).is_err());
    assert_eq!(APPLIED.load(Ordering::Relaxed), 1);
    assert!(
        alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty() && third.delivery.rx.is_empty()
    );
    Ok(())
}

/// Malformed, expired, third-party and stale requests never reach policy.
///
/// # Errors
///
/// Propagates setup and initial medical request errors.
///
/// # Panics
///
/// Fails if a forged request reaches a policy or clears a live invitation.
#[test]
fn medical_decline_scope() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, _alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let (c, _third) = member(&mut hub, "C", 8, 102.0)?;
    hub.dispatch(a, ASK)?;
    bob.delivery.rx.try_recv()?;
    let original = hub.members[&b].mailbox.invitation;
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |_, _| panic!("unvalidated decline"));
    assert!(hub.dispatch(c, DECLINE).is_err());
    for bad in [
        &DECLINE[..6],
        &[0x86, 0, 37, 0, 0, 0, 0, 0],
        &[0x86, 0, 37, 0, 1, 0, 0],
        &[0x86, 0, 37, 0, 0, 0, 4],
        &[0x86, 0, 37, 0, 0, 0, 8],
    ] {
        assert!(hub.decline_medical(b, bad).is_err());
    }
    assert_eq!(hub.members[&b].mailbox.invitation, original);
    hub.members.get_mut(&b).unwrap().mailbox.invitation = Some((a, Instant::now()));
    assert!(hub.dispatch(b, DECLINE).is_err());
    let stale = Some((SessionId(999), Instant::now() + Duration::from_secs(30)));
    hub.members.get_mut(&b).unwrap().mailbox.invitation = stale;
    assert!(hub.dispatch(b, DECLINE).is_err());
    assert_eq!(hub.members[&b].mailbox.invitation, stale);
    assert!(hub.members[&a].mailbox.consent.is_none());
    assert!(bob.delivery.rx.is_empty());
    Ok(())
}

/// Veto preserves the pending request without granting a medical read.
///
/// # Errors
///
/// Propagates setup, request and decline errors.
///
/// # Panics
///
/// Fails if a veto clears the invitation, delivers a message or fires twice.
#[test]
fn medical_decline_veto() -> anyhow::Result<()> {
    /// Cancelled declines for this test only.
    static VETOES: AtomicUsize = AtomicUsize::new(0);
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    hub.dispatch(a, ASK)?;
    bob.delivery.rx.try_recv()?;
    let previous = hub.members[&b].mailbox.invitation;
    let events = Arc::get_mut(&mut hub.events).unwrap();
    events.before(0, |event, edit| {
        assert!(matches!(event.action, Action::MedicalDecline(_)));
        assert!(matches!(edit, Edit::None));
        Decision::Cancel
    });
    events.observe(|notice| {
        assert!(matches!(notice, Outcome::Cancelled(_)));
        VETOES.fetch_add(1, Ordering::Relaxed);
    });
    hub.dispatch(b, DECLINE)?;
    assert_eq!(hub.members[&b].mailbox.invitation, previous);
    assert!(hub.members[&a].mailbox.consent.is_none());
    assert_eq!(VETOES.load(Ordering::Relaxed), 1);
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    Ok(())
}

/// Preserves the captured N scratch and dressing in saves and private inspections.
///
/// # Errors
///
/// Propagates fixture decoding, save validation and disclosure failures.
///
/// # Panics
///
/// Fails if a conditional part moves the XP boundary, alters wound fields or
/// allows an unrelated inventory edit to discard a saved medical record.
#[test]
fn inspection_preserves_wound() -> anyhow::Result<()> {
    use protocol::vitals::{Snapshot, State};
    let content = &crate::test_registry::registry().definitions;
    let request = CreatePlayer::decode(include_bytes!(
        "../../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    let healthy = character::initial(&request, [101.0, 100.0, 0.0], content)?;
    let anchor = [0, 0, 0, 50, 0, 0xbf, 0x80, 0, 0];
    let start = healthy
        .windows(anchor.len())
        .position(|w| w == anchor)
        .unwrap()
        + anchor.len()
        + 24 * 4;
    for (sample, end, dressed) in [
        (
            include_bytes!("../../../../../../protocol/tests/fixtures/vitals/167-n12681.bin")
                .as_slice(),
            1598,
            false,
        ),
        (
            include_bytes!("../../../../../../protocol/tests/fixtures/vitals/167-n14602.bin")
                .as_slice(),
            1614,
            true,
        ),
    ] {
        let State::Damage(reference) = Snapshot::decode(sample)?.state else {
            panic!("missing reference body")
        };
        let mut save = healthy.clone();
        save.splice(start..start + 17 * 93, sample[13..end].iter().copied());
        let mut inventory = character::Inventory::from_character(&save, content)?;
        assert_eq!(inventory.body_parts(), &reference.parts);
        assert_eq!(inventory.to_character()?, save);
        let belt = inventory.ids().next().unwrap();
        assert!(inventory.set_worn(belt, false)?);
        let modified = inventory.to_character()?;
        let reloaded = character::Inventory::from_character(&modified, content)?;
        assert_eq!(reloaded.body_parts(), &reference.parts);
        let mut hub = Hub::default();
        let (a, mut alice) = member(&mut hub, "A", 0, 100.0)?;
        let (b, _bob) = member(&mut hub, "B", 4, 101.0)?;
        hub.members
            .get_mut(&b)
            .unwrap()
            .inventory
            .as_mut()
            .unwrap()
            .1 = reloaded;
        hub.members.get_mut(&a).unwrap().mailbox.consent =
            Some((b, Instant::now() + Duration::from_secs(30)));
        hub.dispatch(a, START)?;
        let report = alice.delivery.rx.try_recv()?;
        let part = &reference.parts[4];
        let contains = |needle: &[u8]| report.body.windows(needle.len()).any(|s| s == needle);
        assert!(contains(
            &[&[64, 4, 1][..], &part.health.to_be_bytes()].concat()
        ));
        assert!(contains(
            &[&[16][..], &part.infection.unwrap().to_be_bytes(), &[17, 1]].concat()
        ));
        assert_eq!(contains(b"SampleFabric"), dressed);
        assert_eq!(contains(&[7, 1, 13]), !dressed);
        save.remove(start + 4 * 93 + 12);
        assert!(character::Inventory::from_character(&save, content).is_err());
    }
    Ok(())
}

/// Reports one successful read and rejects unauthorized repeat disclosure.
///
/// # Errors
///
/// Propagates setup, routing and expected delivery failures.
///
/// # Panics
///
/// Fails on disclosure before consent, to a third party or twice for one grant.
#[test]
fn inspection_once() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let mut events = EventManager::default();
    events.observe(|notice| {
        if matches!(
            notice,
            Outcome::Applied(Event {
                action: Action::Inspection { .. },
                ..
            })
        ) {
            READS.fetch_add(1, Ordering::Relaxed);
        }
    });
    hub.events = Arc::new(events);
    let (a, mut alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let (c, third) = member(&mut hub, "C", 8, 102.0)?;
    assert!(hub.dispatch(a, START).is_err());
    hub.dispatch(a, ASK)?;
    bob.delivery.rx.try_recv()?;
    hub.dispatch(b, ACCEPT)?;
    alice.delivery.rx.try_recv()?;
    assert!(hub.dispatch(c, START).is_err());
    hub.dispatch(a, START)?;
    let report = alice.delivery.rx.try_recv()?;
    assert_eq!(report.subject, Some((OnlineId(4), b)));
    assert!(matches!(report.mode, Mode::Reliable));
    assert_eq!(&report.body[..9], &[0x86, 0, 24, 2, 0, 0, 0, 4, 50]);
    assert_eq!(report.body.len(), 8 + 11 + 17 * 8 + 1);
    for (index, part) in report.body[19..155].as_chunks::<8>().0.iter().enumerate() {
        assert_eq!(*part, [64, u8::try_from(index)?, 1, 0x42, 0xc8, 0, 0, 65]);
    }
    assert!(hub.dispatch(a, START).is_err());
    assert!(
        alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty() && third.delivery.rx.is_empty()
    );
    assert_eq!(READS.load(Ordering::Relaxed), 1);
    Ok(())
}

/// A stopped, expired, distant or stale grant cannot identify another player.
///
/// # Errors
///
/// Propagates unexpected admission or control failures.
///
/// # Panics
///
/// Fails if a stale identity, different floor or revoked read is accepted.
#[test]
fn inspection_scope() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, _bob) = member(&mut hub, "B", 4, 101.0)?;
    let deadline = Instant::now() + Duration::from_secs(30);
    hub.members.get_mut(&a).unwrap().mailbox.consent = Some((b, deadline));
    hub.dispatch(a, STOP)?;
    assert!(hub.dispatch(a, START).is_err());
    hub.members.get_mut(&a).unwrap().mailbox.consent = Some((b, Instant::now()));
    assert!(hub.inspect(a, START).is_err());
    hub.members.get_mut(&a).unwrap().mailbox.consent = Some((b, deadline));
    for pos in [[100.0, 100.0, 1.0], [103.0, 100.0, 0.0], [100.0, 97.0, 0.0]] {
        hub.members.get_mut(&b).unwrap().position = pos;
        assert!(hub.inspect(a, START).is_err());
    }
    hub.members.get_mut(&a).unwrap().mailbox.consent = Some((SessionId(999), deadline));
    assert!(hub.inspect(a, START).is_err());
    assert!(alice.delivery.rx.is_empty());
    Ok(())
}

/// Checks that a report cannot overwrite a skill or disclose private XP.
///
/// # Errors
///
/// Propagates setup, routing and remote perk codec failures.
///
/// # Panics
///
/// Fails on an echo, a fabricated boost or disclosure to an unrelated player.
#[test]
fn perks_from_saved_levels() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "A", 0, 100.0)?;
    let (_, mut bob) = member(&mut hub, "B", 4, 101.0)?;
    let (_, third) = member(&mut hub, "C", 8, 2000.0)?;
    let mut report = *include_bytes!("../../../../../../protocol/tests/fixtures/connect-perks.bin");
    for byte in [7, 11, 15] {
        report[byte] = 10;
    }
    hub.dispatch(a, &report)?;
    let refresh = bob.delivery.effects_rx.try_recv()?;
    assert_eq!(refresh.subject, Some((OnlineId(0), a)));
    assert!(matches!(refresh.mode, Mode::Reliable));
    let levels = RemotePerks::decode(&refresh.body)?;
    assert_eq!(
        (levels.player, levels.sneak, levels.strength, levels.fitness),
        (OnlineId(0), 0, 5, 5)
    );
    assert!(alice.delivery.effects_rx.is_empty() && third.delivery.effects_rx.is_empty());
    report[3] = 1;
    assert!(hub.dispatch(a, &report).is_err());
    report[3] = 0;
    report[15] = 11;
    assert!(hub.dispatch(a, &report).is_err());
    assert!(bob.delivery.effects_rx.is_empty());
    Ok(())
}

/// Rejecting either read leaves consent, saved state and all mailboxes untouched.
///
/// # Errors
///
/// Propagates unexpected setup or validation failures.
///
/// # Panics
///
/// Fails if a veto consumes a grant, discloses a snapshot or notifies twice.
#[test]
fn survivor_veto() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "A", 0, 100.0)?;
    let (b, bob) = member(&mut hub, "B", 4, 101.0)?;
    let grant = Some((b, Instant::now() + Duration::from_secs(30)));
    hub.members.get_mut(&a).unwrap().mailbox.consent = grant;
    let mut events = EventManager::default();
    events.before(0, |event, _| match event.action {
        Action::Perks | Action::Inspection { .. } => Decision::Cancel,
        _ => Decision::Allow,
    });
    events.observe(|notice| {
        if matches!(notice, Outcome::Cancelled(_)) {
            DENIED.fetch_add(1, Ordering::Relaxed);
        }
    });
    hub.events = Arc::new(events);
    hub.dispatch(a, START)?;
    hub.dispatch(
        a,
        include_bytes!("../../../../../../protocol/tests/fixtures/connect-perks.bin"),
    )?;
    assert_eq!(hub.members[&a].mailbox.consent, grant);
    assert!(alice.delivery.rx.is_empty() && bob.delivery.effects_rx.is_empty());
    assert_eq!(DENIED.load(Ordering::Relaxed), 2);
    Ok(())
}
