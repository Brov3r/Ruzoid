//! Server-level replay of cabin actions and driver-only physics on a local road.

use super::*;
use crate::{
    events::Decision,
    vehicles::sedan::{Saved, bindings},
};
use protocol::{
    equipment::ItemId,
    objects::VehicleId,
    vehicles::motion::{Delivery, Motion},
};
use std::sync::atomic::AtomicUsize;
use world::vehicles::driving::Drive;

/// Reads a sanitized stock-client request or server receipt by `name`.
macro_rules! car_sample {
    ($name:literal) => {
        include_bytes!(concat!(
            "../../../../../../protocol/tests/fixtures/vehicles/",
            $name,
            ".bin"
        ))
        .as_slice()
    };
}

/// Installs the capture's seat target on an empty ground tile.
///
/// # Errors
///
/// Propagates missing item bindings or unsupported geometry.
pub(super) fn road() -> anyhow::Result<Hub> {
    let saved = Saved {
        id: VehicleId(254),
        first: ItemId(1000),
        pose: Drive::parked([100., 100.], [0., 1.]).ok_or(Error::Field)?,
        charge: 1.0,
    };
    let parts = bindings(crate::test_registry::registry().dictionary().items)?;
    Ok(Hub {
        sedan: Some(sedan::Sedan::new(
            saved,
            parts,
            Instant::now() - Duration::from_secs(620),
        )),
        ..Hub::default()
    })
}

/// Takes `session` through the captured left rear door to the driver's seat in `hub`.
///
/// # Errors
///
/// Propagates rejection of any valid step.
///
/// # Panics
///
/// Fails if the fresh session cannot enter or switch to the unoccupied front.
pub(super) fn board(hub: &mut Hub, session: SessionId) -> anyhow::Result<()> {
    hub.publish_sedan(Instant::now());
    for sample in [
        car_sample!("door-open-rear"),
        car_sample!("seat-enter"),
        car_sample!("seat-inside"),
        car_sample!("door-close-rear"),
        car_sample!("seat-switch"),
    ] {
        hub.dispatch(session, sample)?;
    }
    assert!(hub.riding(session));
    assert_eq!(hub.sedan.as_ref().unwrap().driver().unwrap().0, session);
    Ok(())
}

/// Ensures the driver must wait for ignition before either movement mode works.
///
/// # Errors
///
/// Propagates unexpected routing, decoding or delivery failures.
///
/// # Panics
///
/// Fails on duplicate charge, invented control, relay to self or stale ownership.
#[test]
fn start_drive_stop_and_leave() -> anyhow::Result<()> {
    let mut hub = road()?;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
    let (b, mut bob) = member(&mut hub, "Bob", 8, 102.)?;
    let (_, distant) = member(&mut hub, "Far", 12, 500.)?;
    board(&mut hub, a)?;
    let first = alice.delivery.rx.try_recv()?.body;
    assert!(first.starts_with(&[0x86, 0, 69]));
    assert_eq!(
        &*alice.delivery.rx.try_recv()?.body,
        car_sample!("door-open-accept")
    );
    assert_eq!(
        &*alice.delivery.rx.try_recv()?.body,
        car_sample!("door-open-done")
    );
    let mut motion = Motion::decode(car_sample!("motion-drive"))?;
    motion.vehicle = VehicleId(254);
    motion.time_ms = 620000;
    motion.position = [100.2, 100., 0.31];
    motion.rotation = [0., 0., 0., 1.];
    let report = motion.encode()?;
    assert!(hub.dispatch(a, &report).is_err());
    let start = car_sample!("engine-start");
    assert!(hub.dispatch(b, start).is_err());
    hub.dispatch(a, start)?;
    assert!(hub.dispatch(a, start).is_err());
    assert_eq!(hub.take_sedan_save().unwrap().charge, 0.975);
    assert!(!hub.sedan_dirty());
    let tick = Instant::now() + Duration::from_millis(10);
    hub.publish_sedan(tick);
    hub.publish_sedan(tick + Duration::from_millis(1500));
    assert!(hub.dispatch(a, &report).is_err());
    hub.publish_sedan(tick + Duration::from_millis(1501));
    assert!(hub.dispatch(b, &report).is_err());
    hub.dispatch(a, &report)?;
    assert!(hub.dispatch(a, &report).is_err());
    assert_eq!(
        &*bob.delivery.effects_rx.try_recv()?.body,
        report.as_slice()
    );
    motion.delivery = Delivery::Unreliable;
    motion.time_ms += 1;
    motion.position[0] = 100.3;
    let second = motion.encode()?;
    hub.dispatch(a, &second)?;
    assert_eq!(
        &*bob.delivery.effects_rx.try_recv()?.body,
        second.as_slice()
    );
    assert!(alice.delivery.effects_rx.is_empty());
    assert_eq!(
        hub.take_sedan_save().unwrap().pose.position(),
        [100.3, 100.]
    );
    let mut off = car_sample!("engine-off").to_vec();
    off[3] = 201;
    hub.dispatch(a, &off)?;
    hub.publish_sedan(Instant::now() + Duration::from_millis(2001));
    assert!(distant.delivery.rx.is_empty() && distant.delivery.effects_rx.is_empty());
    hub.leave(a);
    assert!(hub.sedan.as_ref().unwrap().driver().is_none());
    assert!(!hub.riding(a));
    assert!(hub.dispatch(a, &report).is_err());
    Ok(())
}

/// Exercises cancellation, replay and the authoritative release of a seat.
///
/// # Errors
///
/// Propagates an unexpected routing failure.
///
/// # Panics
///
/// Fails if a denied ignition changes the saved state or dispatches twice.
#[test]
fn cancelled_start_and_normal_exit() -> anyhow::Result<()> {
    /// Number of veto outcomes for this isolated generation.
    static CANCELLED: AtomicUsize = AtomicUsize::new(0);
    let mut hub = road()?;
    let (a, _viewer) = member(&mut hub, "Alice", 4, 100.5)?;
    board(&mut hub, a)?;
    let events = Arc::get_mut(&mut hub.events).unwrap();
    events.before(0, |event, _| {
        if matches!(event.action, Action::CarEngine { .. }) {
            Decision::Cancel
        } else {
            Decision::Allow
        }
    });
    events.observe(|outcome| {
        if let Outcome::Cancelled(Event {
            action: Action::CarEngine { .. },
            ..
        }) = outcome
        {
            CANCELLED.fetch_add(1, Ordering::Relaxed);
        }
    });
    let mut start = car_sample!("engine-start").to_vec();
    start[3] = 160;
    hub.dispatch(a, &start)?;
    assert!(hub.dispatch(a, &start).is_err());
    assert!(!hub.sedan_dirty());
    assert_eq!(CANCELLED.load(Ordering::Relaxed), 1);
    hub.dispatch(a, car_sample!("door-open-front"))?;
    hub.dispatch(a, car_sample!("seat-exit"))?;
    assert!(!hub.riding(a));
    hub.dispatch(a, car_sample!("door-close-front"))?;
    assert!(hub.dispatch(a, car_sample!("seat-exit")).is_err());
    Ok(())
}

/// Rejects foreign or duplicate throttle starts without touching the timed sequence.
///
/// # Errors
///
/// Propagates setup, routing or decoding failures.
///
/// # Panics
///
/// Fails on a timed receipt, duplicate cost or a ghost seat on departure.
#[test]
fn throttle_start_is_not_a_timed_action() -> anyhow::Result<()> {
    let mut hub = road()?;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
    let (b, _bob) = member(&mut hub, "Bob", 8, 102.)?;
    board(&mut hub, a)?;
    while alice.delivery.rx.try_recv().is_ok() {}
    let key = b"\x86\x00\xc6\x00\x00\x07vehicle\x00\x0bstartEngine\x00";
    assert!(hub.dispatch(b, key).is_err());
    let last = hub.members[&a].completed[0];
    hub.dispatch(a, key)?;
    assert_eq!(hub.members[&a].completed[0], last);
    assert!(hub.dispatch(a, key).is_err());
    assert_eq!(hub.take_sedan_save().unwrap().charge, 0.975);
    assert!(
        alice
            .delivery
            .rx
            .try_recv()?
            .body
            .starts_with(&[0x86, 0, 70])
    );
    assert!(alice.delivery.rx.is_empty());
    hub.leave(a);
    let now = Instant::now() + Duration::from_secs(1);
    hub.publish_sedan(now);
    hub.publish_sedan(now + Duration::from_secs(2));
    assert!(hub.sedan.as_ref().unwrap().driver().is_none());
    assert!(hub.dispatch(a, key).is_err());
    Ok(())
}

/// The untrusted passenger mask reaches only the distinct driver of the same car.
///
/// # Errors
///
/// Propagates setup, routing or decoding failures.
///
/// # Panics
///
/// Fails on stale relays, mask truncation or forwarding to a bystander.
#[test]
fn passenger_grid_has_one_current_recipient() -> anyhow::Result<()> {
    use protocol::reference::Value::{I16, I32, I64};
    let mut hub = road()?;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
    let (b, mut bob) = member(&mut hub, "Bob", 8, 100.5)?;
    let (c, mut charlie) = member(&mut hub, "Charlie", 12, 101.)?;
    board(&mut hub, a)?;
    let mut open = car_sample!("door-open-rear").to_vec();
    open[46] = 8;
    hub.dispatch(b, &open)?;
    hub.dispatch(b, car_sample!("seat-enter"))?;
    assert!(hub.riding(b));
    for q in [
        &mut alice.delivery.rx,
        &mut bob.delivery.rx,
        &mut charlie.delivery.rx,
    ] {
        while q.try_recv().is_ok() {}
    }
    let mask = i64::MIN + 17;
    let message = reference::encode(
        79,
        Direction::Client,
        &[I32(0), I32(12), I32(13), I64(mask)],
    )?;
    assert!(hub.dispatch(a, &message).is_err());
    assert!(hub.dispatch(c, &message).is_err());
    for fields in [
        [I32(1), I32(12), I32(13), I64(mask)],
        [I32(0), I32(12), I32(22), I64(mask)],
    ] {
        let invalid = reference::encode(79, Direction::Client, &fields)?;
        assert!(hub.dispatch(b, &invalid).is_err());
    }
    assert!(hub.dispatch(b, &message[..22]).is_err());
    let mut oversized = message.clone();
    oversized.push(0);
    assert!(hub.dispatch(b, &oversized).is_err());
    hub.dispatch(b, &message)?;
    let received = alice.delivery.rx.try_recv()?;
    assert_eq!(
        &*received.body,
        reference::encode(
            80,
            Direction::Server,
            &[I16(254), I32(2), I32(12), I32(13), I64(mask)]
        )?
    );
    assert!(
        alice.delivery.rx.is_empty()
            && bob.delivery.rx.is_empty()
            && charlie.delivery.rx.is_empty()
    );
    hub.leave(a);
    assert!(hub.dispatch(b, &message).is_err());
    Ok(())
}

/// Tests the source-only right rear door and checks private correction on veto.
///
/// # Errors
///
/// Propagates fixture setup or unexpected protocol rejection.
///
/// # Panics
///
/// Fails on entry before opening, successful vetoed entry, or a stale seat.
#[test]
fn right_rear_door_and_denied_seat() -> anyhow::Result<()> {
    let mut hub = road()?;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 99.)?;
    hub.publish_sedan(Instant::now());
    let mut enter = car_sample!("seat-enter").to_vec();
    enter[10] = 3;
    hub.dispatch(a, &enter)?;
    assert!(!hub.riding(a));
    let door = car_sample!("door-open-rear");
    let mut open = door[..door.len() - 14].to_vec();
    open.extend_from_slice(b"\x00\x0dDoorRearRight");
    while alice.delivery.rx.try_recv().is_ok() {}
    hub.dispatch(a, &open)?;
    assert_eq!(
        &*alice.delivery.rx.try_recv()?.body,
        car_sample!("door-open-accept")
    );
    assert_eq!(
        &*alice.delivery.rx.try_recv()?.body,
        car_sample!("door-open-done")
    );
    assert!(
        alice
            .delivery
            .rx
            .try_recv()?
            .body
            .starts_with(&[0x86, 0, 70])
    );
    assert!(alice.delivery.rx.is_empty());
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |event, _| {
            if matches!(event.action, Action::CarSeat(_)) {
                Decision::Cancel
            } else {
                Decision::Allow
            }
        });
    hub.dispatch(a, &enter)?;
    assert!(!hub.riding(a));
    assert_eq!(
        &*alice.delivery.rx.try_recv()?.body,
        &[0x86, 0, 82, 0, 254, 0, 4, 0, 0, 0, 3]
    );
    assert!(alice.delivery.rx.is_empty());
    Ok(())
}

/// Checks independent sound registration, deltas and removal under backpressure.
///
/// # Errors
///
/// Propagates missing fixtures, invalid delivery or rejected sound layouts.
///
/// # Panics
///
/// Fails on repeated introductions, incorrect range or a lost sound baseline.
#[test]
fn audible_engine_outlives_visual_range() -> anyhow::Result<()> {
    let mut hub = road()?;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
    let (b, mut bob) = member(&mut hub, "Bob", 8, 300.)?;
    let (_, mut far) = member(&mut hub, "Charlie", 12, 300.125)?;
    board(&mut hub, a)?;
    hub.publish_car_sound();
    assert!(alice.delivery.effects_rx.is_empty());
    assert!(!hub.members[&b].car_known);
    let queue = hub.members[&b].mailbox.effects_tx.clone();
    let held = queue
        .try_reserve_many(queue.max_capacity())
        .map_err(|_| Error::Length)?;
    hub.dispatch(a, car_sample!("engine-start"))?;
    hub.publish_car_sound();
    let first = alice.delivery.effects_rx.try_recv()?.body;
    assert!(first.starts_with(&[0x86, 0, 84, 0, 254, 0, 14]));
    reference::validate(&first, Direction::Server)?;
    assert!(bob.delivery.effects_rx.is_empty());
    drop(held);
    hub.publish_car_sound();
    assert_eq!(&*bob.delivery.effects_rx.try_recv()?.body, &*first);
    assert!(alice.delivery.effects_rx.is_empty());
    let now = Instant::now() + Duration::from_secs(1);
    hub.publish_sedan(now);
    hub.members.get_mut(&b).unwrap().position[0] = 301.;
    hub.publish_car_sound();
    assert_eq!(
        &*bob.delivery.effects_rx.try_recv()?.body,
        &[0x86, 0, 85, 0, 254]
    );
    assert_eq!(
        &*alice.delivery.effects_rx.try_recv()?.body,
        &[0x86, 0, 86, 0, 254, 0, 4, 3]
    );
    hub.publish_sedan(now + Duration::from_secs(2));
    hub.publish_car_sound();
    assert_eq!(
        &*alice.delivery.effects_rx.try_recv()?.body,
        &[0x86, 0, 86, 0, 254, 0, 4, 5]
    );
    let mut motion = Motion::decode(car_sample!("motion-drive"))?;
    motion.vehicle = VehicleId(254);
    motion.time_ms = 620000;
    // First move parallel to the boundary, keeping the listener 200.125 tiles away.
    motion.position = [100., 99.8, 0.31];
    motion.rotation = [0., 0., 0., 1.];
    motion.engine_speed = 1750.0;
    motion.speed_kmh = -6.75;
    motion.transmission = protocol::vehicles::motion::Transmission::Reverse;
    for wheel in &mut motion.wheels {
        wheel.skid = 0.75;
        wheel.steering = -0.25;
    }
    hub.dispatch(a, &motion.encode()?)?;
    hub.publish_car_sound();
    let report = alice.delivery.effects_rx.try_recv()?.body;
    reference::validate(&report, Direction::Server)?;
    assert!(report.starts_with(&[0x86, 0, 86, 0, 254, 0x0c, 0x72]));
    assert!(report.ends_with(&[0x06, 0xa4, 250, 255, 75, 25]));
    hub.publish_car_sound();
    assert!(alice.delivery.effects_rx.is_empty() && bob.delivery.effects_rx.is_empty());
    assert!(far.delivery.effects_rx.is_empty());
    // The car now crosses the boundary. The new listener needs 84, not a delta.
    motion.time_ms += 1;
    motion.position = [100.2, 100., 0.31];
    hub.dispatch(a, &motion.encode()?)?;
    hub.publish_car_sound();
    assert!(
        far.delivery
            .effects_rx
            .try_recv()?
            .body
            .starts_with(&[0x86, 0, 84, 0, 254])
    );
    assert!(
        alice
            .delivery
            .effects_rx
            .try_recv()?
            .body
            .starts_with(&[0x86, 0, 86, 0, 254, 0, 2])
    );
    assert!(bob.delivery.effects_rx.is_empty());
    Ok(())
}

/// Boarding retires pending foot contact and suppresses passenger injury reports.
///
/// # Errors
///
/// Propagates an unexpected packet, setup or queue failure.
///
/// # Panics
///
/// Fails on any remaining contact or queued character write.
#[test]
fn riders_do_not_step_on_glass() -> anyhow::Result<()> {
    let mut hub = road()?;
    let (a, _viewer) = member(&mut hub, "Alice", 4, 100.5)?;
    hub.members.get_mut(&a).unwrap().glass_step = Some(protocol::objects::Square {
        x: 100,
        y: 100,
        z: 0,
    });
    board(&mut hub, a)?;
    assert!(hub.members[&a].glass_step.is_none());
    hub.dispatch(a, b"\x86\x00\xaf\x00\x00")?;
    assert!(!hub.items.has_pending(a));
    Ok(())
}

/// Replays both unacknowledged hood and trunk requests from the live drive.
///
/// # Errors
///
/// Propagates an unexpected routing or receipt failure.
///
/// # Panics
///
/// Fails on a missing receipt, wrong part or disclosure after a remote attempt.
#[test]
fn panels_finish_and_leave_the_timed_queue_free() -> anyhow::Result<()> {
    for (sample, car_y, part) in [
        (car_sample!("door-open-hood"), 97.2, 11),
        (car_sample!("door-open-trunk"), 102.8, 0),
    ] {
        let mut hub = Hub::default();
        let saved = Saved {
            id: VehicleId(1),
            first: ItemId(1),
            pose: Drive::parked([100., car_y], [0., 1.]).ok_or(Error::Field)?,
            charge: 1.0,
        };
        hub.sedan = Some(sedan::Sedan::new(
            saved,
            bindings(crate::test_registry::registry().dictionary().items)?,
            Instant::now(),
        ));
        let (a, mut alice) = member(&mut hub, "Alice", 0, 100.)?;
        let (_, mut bob) = member(&mut hub, "Bob", 4, 102.)?;
        hub.publish_sedan(Instant::now());
        let closed = alice.delivery.rx.try_recv()?.body;
        assert_eq!(closed, bob.delivery.rx.try_recv()?.body);
        hub.dispatch(a, sample)?;
        let action = sample[3];
        let accept = alice.delivery.rx.try_recv()?.body;
        assert_eq!(
            &*accept,
            &[0x86, 0, 122, action, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            &*alice.delivery.rx.try_recv()?.body,
            &[0x86, 0, 122, action, 3, 0, 0]
        );
        let open = alice.delivery.rx.try_recv()?.body;
        assert!(open.starts_with(&[0x86, 0, 70]));
        assert!(open.ends_with(&[1, 0, 6, part, 0, 3, 1, 0, 0, 255, 255]));
        assert_eq!(open, bob.delivery.rx.try_recv()?.body);
        assert!(hub.dispatch(a, sample).is_err());
        hub.decline_request(a, sample);
        assert!(alice.delivery.rx.is_empty());
        hub.members.get_mut(&a).unwrap().car_known = false;
        hub.publish_sedan(Instant::now());
        let reopened = alice.delivery.rx.try_recv()?.body;
        assert_eq!(
            closed
                .iter()
                .zip(reopened.iter())
                .filter(|(a, b)| a != b)
                .count(),
            1
        );
        let mut close = sample.to_vec();
        close[3] = action + 1;
        close[8] = 18;
        close.splice(11..15, b"Close".iter().copied());
        hub.members.get_mut(&a).unwrap().position[1] = 2. * car_y - 100.;
        assert!(hub.dispatch(a, &close).is_err());
        hub.decline_request(a, &close);
        assert_eq!(
            &*alice.delivery.rx.try_recv()?.body,
            &[0x86, 0, 122, action + 1, 0, 0, 0]
        );
        assert!(bob.delivery.rx.is_empty());
        hub.members.get_mut(&a).unwrap().position[1] = 100.;
        close[3] += 1;
        hub.dispatch(a, &close)?;
        assert!(
            bob.delivery
                .rx
                .try_recv()?
                .body
                .ends_with(&[1, 0, 6, part, 0, 3, 0, 0, 0, 255, 255])
        );
    }
    Ok(())
}

/// Verifies brake indication routing, late visibility, replay and driver cleanup.
///
/// # Errors
///
/// Propagates an unexpected routing or delivery failure.
///
/// # Panics
///
/// Fails on forged control, duplicate observation or stale lights after a seat change.
#[test]
fn brake_lights_follow_the_driver() -> anyhow::Result<()> {
    /// Accepted brake changes, excluding publication and cleanup.
    static CHANGES: AtomicUsize = AtomicUsize::new(0);
    let mut hub = road()?;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
    let (b, mut bob) = member(&mut hub, "Bob", 8, 102.)?;
    let (_, far) = member(&mut hub, "Far", 12, 500.)?;
    board(&mut hub, a)?;
    while alice.delivery.rx.try_recv().is_ok() {}
    while bob.delivery.rx.try_recv().is_ok() {}
    Arc::get_mut(&mut hub.events).unwrap().observe(|outcome| {
        if let Outcome::Applied(Event {
            action: Action::CarSignal { .. },
            ..
        }) = outcome
        {
            CHANGES.fetch_add(1, Ordering::Relaxed);
        }
    });
    let on = car_sample!("stoplights-on-command");
    let off = car_sample!("stoplights-off-command");
    assert!(hub.dispatch(b, on).is_err());
    assert!(hub.dispatch(a, &on[..41]).is_err());
    hub.dispatch(a, on)?;
    assert_eq!(
        &alice.delivery.rx.try_recv()?.body[17..],
        &car_sample!("stoplights-on")[17..]
    );
    assert_eq!(
        &bob.delivery.rx.try_recv()?.body[17..],
        &car_sample!("stoplights-on")[17..]
    );
    hub.dispatch(a, on)?;
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    let (_, mut late) = member(&mut hub, "Late", 16, 102.)?;
    hub.publish_sedan(Instant::now());
    assert!(
        late.delivery
            .rx
            .try_recv()?
            .body
            .starts_with(&[0x86, 0, 69])
    );
    assert_eq!(late.delivery.rx.try_recv()?.body[22], 1);
    hub.dispatch(a, off)?;
    assert_eq!(late.delivery.rx.try_recv()?.body[22], 0);
    hub.dispatch(a, on)?;
    assert_eq!(late.delivery.rx.try_recv()?.body[22], 1);
    hub.leave(a);
    assert!(hub.dispatch(a, on).is_err());
    let mut released = 0;
    while let Ok(update) = late.delivery.rx.try_recv() {
        if update.body.get(17..) == car_sample!("stoplights-off").get(17..) {
            released += 1;
        }
    }
    assert_eq!(released, 1);
    assert!(far.delivery.rx.is_empty());
    assert!(!hub.sedan_dirty());
    assert_eq!(CHANGES.load(Ordering::Relaxed), 3);
    Ok(())
}

/// A closed trunk can be locked and unlatched by the seated owner.
///
/// # Errors
///
/// Propagates an unexpected routing or delivery failure.
///
/// # Panics
///
/// Fails on replay, a forged lock, a missing receipt or a mismatched lock bit.
#[test]
fn trunk_lock_releases_the_timed_queue() -> anyhow::Result<()> {
    let mut hub = road()?;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
    let (b, mut bob) = member(&mut hub, "Bob", 8, 102.)?;
    board(&mut hub, a)?;
    while alice.delivery.rx.try_recv().is_ok() {}
    while bob.delivery.rx.try_recv().is_ok() {}
    let mut lock = car_sample!("door-lock").to_vec();
    lock[3] = 170;
    lock[46] = 4;
    lock[57] = 254;
    let mut unlock = car_sample!("door-unlock").to_vec();
    unlock[3] = 171;
    assert!(hub.dispatch(b, &lock).is_err());
    for (request, locked) in [(&lock, true), (&unlock, false)] {
        hub.dispatch(a, request)?;
        let accepted = alice.delivery.rx.try_recv()?.body;
        assert_eq!(&accepted[..5], &[0x86, 0, 122, request[3], 2]);
        assert_eq!(
            &accepted[7..15],
            &if locked { 0_i64 } else { 20 }.to_be_bytes()
        );
        assert_eq!(
            &*alice.delivery.rx.try_recv()?.body,
            &[0x86, 0, 122, request[3], 3, 0, 4]
        );
        let report = alice.delivery.rx.try_recv()?.body;
        assert_eq!(report, bob.delivery.rx.try_recv()?.body);
        assert!(report.ends_with(&[0, 0, 3, 0, u8::from(locked), 0, 255, 255]));
        assert!(hub.dispatch(a, request).is_err());
        hub.decline_request(a, request);
        assert!(alice.delivery.rx.is_empty());
    }
    Ok(())
}

/// Checks that a brake edge preserves the dashboard switch and never operates the horn.
///
/// # Errors
///
/// Propagates an unexpected routing or delivery failure.
///
/// # Panics
///
/// Fails on independent switch loss, a denied update reaching peers or a duplicate veto.
#[test]
fn lights_horn_and_private_brake_correction() -> anyhow::Result<()> {
    /// Exactly one veto per attempted pedal edge.
    static CANCELS: AtomicUsize = AtomicUsize::new(0);
    let mut hub = road()?;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
    let (b, mut bob) = member(&mut hub, "Bob", 8, 102.)?;
    board(&mut hub, a)?;
    while alice.delivery.rx.try_recv().is_ok() {}
    while bob.delivery.rx.try_recv().is_ok() {}
    let lights = car_sample!("headlights-on-command");
    let horn = car_sample!("horn-start-command");
    assert!(hub.dispatch(b, lights).is_err());
    assert!(hub.dispatch(b, horn).is_err());
    hub.dispatch(a, lights)?;
    hub.dispatch(a, lights)?;
    for queue in [&mut alice.delivery.rx, &mut bob.delivery.rx] {
        assert_eq!(&queue.try_recv()?.body[21..], &[1, 0, 4, 1, 1, 1, 1, 255]);
        assert!(queue.is_empty());
    }
    let events = Arc::get_mut(&mut hub.events).unwrap();
    events.before(0, |event, _| {
        if matches!(
            event.action,
            Action::CarSignal {
                signal: crate::events::CarSignal::Brake,
                ..
            }
        ) {
            Decision::Cancel
        } else {
            Decision::Allow
        }
    });
    events.observe(|outcome| {
        if matches!(
            outcome,
            Outcome::Cancelled(Event {
                action: Action::CarSignal { .. },
                ..
            })
        ) {
            CANCELS.fetch_add(1, Ordering::Relaxed);
        }
    });
    for _ in 0..2 {
        hub.dispatch(a, car_sample!("stoplights-on-command"))?;
        assert_eq!(
            &alice.delivery.rx.try_recv()?.body[21..],
            &[1, 0, 4, 1, 1, 1, 1, 255]
        );
    }
    assert!(bob.delivery.rx.is_empty());
    assert_eq!(CANCELS.load(Ordering::Relaxed), 1);
    for (command, update) in [
        (horn, car_sample!("horn-on")),
        (car_sample!("horn-stop-command"), car_sample!("horn-off")),
    ] {
        hub.dispatch(a, command)?;
        assert_eq!(&alice.delivery.rx.try_recv()?.body[17..], &update[17..]);
        assert_eq!(&bob.delivery.rx.try_recv()?.body[17..], &update[17..]);
    }
    assert!(!hub.sedan_dirty());
    Ok(())
}

/// A running engine powers the selected heater mode until it shuts down.
///
/// # Errors
///
/// Propagates an unexpected routing or delivery failure.
///
/// # Panics
///
/// Fails on bypassing the engine check, repeated toggles or loss of the shutdown update.
#[test]
fn climate_control_requires_running_car() -> anyhow::Result<()> {
    let mut hub = road()?;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
    let (b, mut bob) = member(&mut hub, "Bob", 8, 102.)?;
    board(&mut hub, a)?;
    let request = car_sample!("heater-command");
    assert!(hub.dispatch(a, request).is_err());
    hub.dispatch(a, car_sample!("start-engine-command"))?;
    let tick = Instant::now() + Duration::from_secs(1);
    hub.publish_sedan(tick);
    hub.publish_sedan(tick + Duration::from_secs(2));
    while alice.delivery.rx.try_recv().is_ok() {}
    while bob.delivery.rx.try_recv().is_ok() {}
    assert!(hub.dispatch(b, request).is_err());
    hub.dispatch(a, request)?;
    hub.dispatch(a, request)?;
    let report = alice.delivery.rx.try_recv()?.body;
    assert_eq!(report, bob.delivery.rx.try_recv()?.body);
    assert_eq!(report.len(), 67);
    assert_eq!(&report[17..19], &16_u16.to_be_bytes());
    assert!(bob.delivery.rx.is_empty());
    let mut off = car_sample!("engine-off").to_vec();
    off[3] = 201;
    hub.dispatch(a, &off)?;
    let mut released = 0;
    while let Ok(update) = bob.delivery.rx.try_recv() {
        if update.body.len() == 67 {
            assert_eq!(update.body[64], 0);
            released += 1;
        }
    }
    assert_eq!(released, 1);
    Ok(())
}
