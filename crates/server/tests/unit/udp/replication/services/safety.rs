//! Timed safety transitions across actor, observer, admission and veto boundaries.

use super::*;
use crate::events::Decision;
use protocol::{connected::Safety, cooperative::Packet};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Matches all nine repeated client button presses from the solo check.
const PRESS: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/cooperative/safety.bin");

/// A pending transition cannot restart or leak ahead of the observer's introduction.
///
/// # Errors
///
/// Propagates setup, valid request and notification failures.
///
/// # Panics
///
/// Fails on wrong timer units, stale flags, early activation or extra announcements.
#[test]
fn safety_change_and_observers() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (_, mut alice) = member(&mut hub, "Alice", 0, 100.0)?;
    let (b, mut bob) = member(&mut hub, "Bob", 4, 101.0)?;
    let id = OnlineId(4);
    let now = Instant::now();
    alice.refresh(now)?;
    let track = alice.tracks.get_mut(&id).unwrap();
    let (before, _) = track.next(id, now)?.unwrap();
    track.pending = true;
    hub.toggle_safety(b, PRESS, now)?;
    let off = Safety {
        enabled: false,
        toggle: 2.0,
        ..Safety::default()
    };
    let reply = bob.delivery.rx.try_recv()?;
    assert_eq!(reply.mode, Mode::Reliable);
    assert_eq!(&*reply.body, off.notification(id)?);
    assert!(bob.delivery.rx.is_empty());
    assert!(track.next(id, now)?.is_none());
    track.pending = false;
    let (update, mode) = track.next(id, now + Duration::from_millis(500))?.unwrap();
    assert_eq!(mode, Mode::Reliable);
    assert_eq!(
        &*update,
        include_bytes!("../../../../../../protocol/tests/fixtures/cooperative/safety-remote.bin")
    );
    let subject = hub.members.get_mut(&b).unwrap();
    assert!(subject.intro.is_none());
    let during = subject.show(b)?.intro.unwrap();
    assert_ne!(before, during);
    assert!(subject.intro.is_none());
    let turn_on = Packet::Safety {
        player: None,
        enabled: false,
        previous: true,
        cooldown: 0.0,
        toggle: 0.0,
    }
    .encode()?;
    hub.toggle_safety(b, PRESS, now + Duration::from_millis(982))?;
    hub.toggle_safety(b, &turn_on, now + Duration::from_secs(1))?;
    for ms in [1702, 2018, 2216, 4156, 4417, 4616, 4816] {
        hub.toggle_safety(b, PRESS, now + Duration::from_millis(ms))?;
    }
    assert!(bob.delivery.rx.is_empty());
    let enable = now + Duration::from_secs(5);
    hub.toggle_safety(b, &turn_on, enable)?;
    let arming = Safety {
        enabled: false,
        previous: false,
        toggle: 2.0,
        cooldown: 0.0,
    };
    assert_eq!(&*bob.delivery.rx.try_recv()?.body, arming.notification(id)?);
    let state = *hub.members[&b].safety.borrow();
    assert!(!state.current(enable + Duration::from_millis(1999)).enabled);
    let ready = enable + Duration::from_secs(2);
    assert_eq!(
        state.current(ready),
        Safety {
            previous: false,
            ..Safety::default()
        }
    );
    assert_eq!(
        &*track.next(id, ready)?.unwrap().0,
        state.current(ready).notification(id)?
    );
    assert!(track.next(id, ready)?.is_none());
    Ok(())
}

/// A late observer receives settled protection with no cached initial value.
///
/// # Errors
///
/// Propagates validated introductions, policy and notification failures.
///
/// # Panics
///
/// Fails on stale cached protection, wrong account scope or a fabricated cooldown.
#[test]
fn safety_late_arrival() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (actor, _viewer) = member(&mut hub, "Alice", 0, 100.0)?;
    let before = hub
        .members
        .get_mut(&actor)
        .unwrap()
        .show(actor)?
        .intro
        .unwrap();
    hub.toggle_safety(actor, PRESS, Instant::now() - Duration::from_secs(3))?;
    let (_, mut later) = member(&mut hub, "Bob", 4, 100.0)?;
    let now = Instant::now();
    later.refresh(now)?;
    let id = OnlineId(0);
    let track = later.tracks.get_mut(&id).unwrap();
    let (after, _) = track.next(id, now)?.unwrap();
    assert_eq!(before.len(), after.len());
    let changed = before
        .iter()
        .zip(after.iter())
        .filter(|(a, b)| a != b)
        .collect::<Vec<_>>();
    assert_eq!(changed, [(&1, &0)]);
    assert!(track.next(id, now)?.is_none());
    hub.leave(actor);
    assert!(!hub.safety_enabled(world::simulation::PlayerId(1)));
    assert!(hub.safety_enabled(world::simulation::PlayerId(5)));
    assert!(hub.dispatch(actor, PRESS).is_err());
    Ok(())
}

/// Counts veto observations without installing shared policies on other tests.
static VETOED: AtomicUsize = AtomicUsize::new(0);

/// A forged slot, fabricated timers and cancelled presses cannot activate safety changes.
///
/// # Errors
///
/// Propagates fixture, valid input or setup errors.
///
/// # Panics
///
/// Fails on an accepted slot, bypassed rate limit, duplicate decision or delivery.
#[test]
fn safety_veto_and_limits() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let events = Arc::get_mut(&mut hub.events).unwrap();
    events.before(0, |event, _| match event.action {
        Action::Safety { .. } => Decision::Cancel,
        _ => Decision::Allow,
    });
    events.observe(|outcome| {
        if matches!(outcome, Outcome::Cancelled(_)) {
            VETOED.fetch_add(1, Ordering::Relaxed);
        }
    });
    let (a, alice) = member(&mut hub, "A", 0, 100.0)?;
    let mut forged = PRESS.to_vec();
    forged[4] = 4;
    assert!(hub.dispatch(a, &forged).is_err());
    forged[4] = 0;
    forged[7..11].copy_from_slice(&3f32.to_be_bytes());
    hub.dispatch(a, &forged)?;
    hub.dispatch(a, PRESS)?;
    hub.dispatch(a, PRESS)?;
    assert!(hub.dispatch(a, PRESS).is_err());
    assert_eq!(VETOED.load(Ordering::Relaxed), 2);
    assert!(alice.delivery.rx.is_empty());
    assert_eq!(
        hub.members[&a].safety.borrow().current(Instant::now()),
        Safety::default()
    );
    Ok(())
}
