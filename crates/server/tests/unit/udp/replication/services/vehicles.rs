//! Verified empty registration and targeted removal at the live viewer boundary.

use super::*;
use world::vehicles::{Catalog, Fleet};

/// Includes one sanitized `sample` from the object codec tests.
macro_rules! object {
    ($sample:literal) => {
        include_bytes!(concat!(
            "../../../../../../protocol/tests/fixtures/objects-",
            $sample,
            ".bin"
        ))
        .as_slice()
    };
}

/// Exercises the captured entry and switch against another visible saved occupant.
///
/// # Errors
///
/// Propagates setup, routing or decoding failures.
///
/// # Panics
///
/// Fails on a global rather than script ordinal, leaked passenger state or reassignment.
#[test]
fn contested_seats() -> anyhow::Result<()> {
    use protocol::vehicles::seats::{Action, Change, Seat};
    use world::simulation::PlayerId;
    let enter = include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/seat-enter.bin");
    let switch =
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/seat-switch.bin");
    for switching in [false, true] {
        let mut hub = Hub::default();
        let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
        let (b, bob) = member(&mut hub, "Bob", 8, 101.0)?;
        assert!(hub.members[&a].changes.is_some() && hub.members[&b].changes.is_some());
        let seats = ["FrontLeft", "FrontRight", "RearLeft", "RearRight"].map(str::to_owned);
        let parts = seats.each_ref().map(|name| format!("Seat{name}"));
        let mut dictionary = seats.clone();
        dictionary.reverse();
        let mut catalog = Catalog::new(&parts, &dictionary)?;
        catalog.register("CarNormal", &parts, &seats)?;
        hub.vehicles = Fleet::new(Arc::new(catalog));
        hub.vehicles
            .restore(254, "CarNormal", [100.5, 100.0, 0.0])?;
        assert!(hub.dispatch(a, switch).is_err());
        hub.dispatch(a, enter)?;
        assert!(alice.delivery.rx.is_empty());
        let (request, correction, ordinal) = if switching {
            hub.vehicles.seat(254, "RearLeft", PlayerId(5))?;
            hub.vehicles.seat(254, "FrontLeft", PlayerId(9))?;
            (
                switch.as_slice(),
                Action::Switch {
                    from: Seat(0),
                    to: Seat(2),
                },
                0,
            )
        } else {
            hub.vehicles.seat(254, "RearLeft", PlayerId(9))?;
            (enter.as_slice(), Action::Exit { from: Seat(2) }, 2)
        };
        assert!(hub.dispatch(a, &request[..request.len() - 1]).is_err());
        hub.dispatch(a, request)?;
        let reply = alice.delivery.rx.try_recv()?;
        assert!(matches!(reply.mode, Mode::Ordered(Channel(0))));
        let (update, player) = Change::decode_update(&reply.body)?;
        assert_eq!(
            (update.vehicle.0, player, update.action),
            (254, OnlineId(4), correction)
        );
        assert_eq!(hub.vehicles.passenger(254, ordinal), Some(PlayerId(9)));
        assert_eq!(hub.vehicles.is_seated(PlayerId(5)), switching);
        assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
        hub.index.upsert(b, [500.0, 100.0, 0.0], 13);
        assert!(hub.dispatch(a, request).is_err());
        hub.leave(b);
        assert!(hub.dispatch(a, request).is_err());
        assert!(alice.delivery.rx.is_empty());
        hub.leave(a);
        assert!(hub.dispatch(a, request).is_err());
    }
    Ok(())
}

/// Checks registration, range, privacy and request validation without spawning a car.
///
/// # Errors
///
/// Propagates an invalid model, fixture, membership or delivery.
///
/// # Panics
///
/// Fails on a false reply, a missing correction, a leaked observer update or deletion.
#[test]
fn vehicle_relevance_is_private() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "A", 0, 100.5)?;
    let (b, bob) = member(&mut hub, "B", 4, 500.0)?;
    hub.initial_registries(a);
    for expected in [object!("no-towing"), object!("metadata")] {
        let reply = alice.delivery.rx.try_recv()?;
        assert!(matches!(reply.mode, Mode::Reliable));
        assert_eq!(&*reply.body, expected);
    }
    hub.dispatch(a, object!("vehicle-check"))?;
    assert!(alice.delivery.rx.is_empty());
    let parts = ["SeatFrontLeft".to_owned()];
    let seats = ["FrontLeft".to_owned()];
    let mut models = Catalog::new(&parts, &seats)?;
    models.register("CarNormal", &parts, &seats)?;
    hub.vehicles = Fleet::new(Arc::new(models));
    hub.vehicles
        .restore(10, "CarNormal", [164.51, 100.0, 0.0])?;
    hub.vehicles.restore(11, "CarNormal", [164.5, 164.0, 1.0])?;
    hub.initial_registries(a);
    assert_eq!(&*alice.delivery.rx.try_recv()?.body, object!("metadata"));
    hub.dispatch(a, object!("vehicle-full"))?;
    hub.dispatch(a, object!("vehicle-mixed"))?;
    assert!(hub.dispatch(a, &object!("vehicle-pair")[..12]).is_err());
    assert!(alice.delivery.rx.is_empty());
    hub.dispatch(a, object!("vehicle-pair"))?;
    let correction = alice.delivery.rx.try_recv()?;
    assert_eq!(&*correction.body, object!("vehicle-remove"));
    assert!(matches!(correction.mode, Mode::Ordered(Channel(0))));
    assert!(hub.vehicles.get(10).is_some());
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    hub.leave(b);
    assert!(hub.dispatch(b, object!("vehicle-pair")).is_err());
    Ok(())
}

/// A three-car query is atomic even when the first two entries need a correction.
///
/// # Errors
///
/// Propagates setup, validation and private delivery failures.
///
/// # Panics
///
/// Fails if a malformed suffix leaks partial results or a distant vehicle is missed.
#[test]
fn vehicle_three_probes() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "A", 0, 100.5)?;
    let (_, bob) = member(&mut hub, "B", 4, 500.0)?;
    let parts = ["SeatFrontLeft".to_owned()];
    let seats = ["FrontLeft".to_owned()];
    let mut models = Catalog::new(&parts, &seats)?;
    models.register("CarNormal", &parts, &seats)?;
    hub.vehicles = Fleet::new(Arc::new(models));
    for (id, x) in [(247, 301.0), (255, 302.0), (254, 100.5)] {
        hub.vehicles.restore(id, "CarNormal", [x, 100.0, 0.0])?;
    }
    let request =
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/three-probes.bin");
    let mut invalid = *request;
    invalid[16] = 3;
    assert!(hub.dispatch(a, &invalid).is_err());
    assert!(alice.delivery.rx.is_empty());
    hub.dispatch(a, request)?;
    for id in [247, 255] {
        let response = alice.delivery.rx.try_recv()?;
        assert!(matches!(response.mode, Mode::Ordered(Channel(0))));
        assert_eq!(&*response.body, [0x86, 0, 76, 0, id]);
    }
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    Ok(())
}

/// Restores `count` west-facing, unoccupied wrecks next to the test player.
///
/// # Errors
///
/// Propagates malformed registration or invalid transforms.
fn parked(count: i16) -> anyhow::Result<Hub> {
    let models = crate::test_registry::registry().vehicles.clone();
    let mut hub = Hub {
        vehicles: Fleet::new(models),
        ..Hub::default()
    };
    for id in 10..10 + count {
        hub.vehicles
            .restore(id, "SUVBurnt", [100.5 + f32::from(id - 10), 100.5, 0.0])?;
        hub.vehicles.restore_wreck(
            id,
            world::vehicles::Wreck {
                rotation: [-0.6, 0.8],
                color: [0.2, 0.5, 0.6],
                key_id: 17,
                mechanical_id: 23,
            },
        )?;
    }
    Ok(hub)
}

/// A fleet of wrecks has no towing constraints and still needs an initial map.
///
/// # Errors
///
/// Propagates setup, registration or delivery errors.
///
/// # Panics
///
/// Fails on a missing or duplicated map, an unexpected linkage or a public reply.
#[test]
fn towing_map_with_vehicles() -> anyhow::Result<()> {
    let mut hub = parked(4)?;
    let (a, mut alice) = member(&mut hub, "Alice", 0, 100.5)?;
    let (b, mut bob) = member(&mut hub, "Bob", 4, 101.5)?;
    hub.initial_registries(a);
    let map = alice.delivery.rx.try_recv()?;
    assert_eq!(&*map.body, object!("no-towing"));
    assert!(matches!(map.mode, Mode::Reliable));
    assert_eq!(&*alice.delivery.rx.try_recv()?.body, object!("metadata"));
    assert!(bob.delivery.rx.is_empty());
    hub.initial_registries(a);
    assert_eq!(&*alice.delivery.rx.try_recv()?.body, object!("metadata"));
    assert!(alice.delivery.rx.is_empty());
    hub.initial_registries(b);
    assert_eq!(&*bob.delivery.rx.try_recv()?.body, object!("no-towing"));
    assert_eq!(&*bob.delivery.rx.try_recv()?.body, object!("metadata"));
    assert!(bob.delivery.rx.is_empty());
    Ok(())
}

/// Rebinds the captured collision claim or driverless release to test IDs.
///
/// The fixture selected by `driver` retains its original collision flag.
/// Only the target vehicle ID and optional driver ID change.
///
/// # Panics
///
/// Fails if either eight-byte sample loses its identifier fields.
fn collision(target: i16, driver: Option<i16>) -> Vec<u8> {
    let mut body = if driver.is_some() {
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/link-collide.bin")
    } else {
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/link-release.bin")
    }
    .to_vec();
    body[3..5].copy_from_slice(&target.to_be_bytes());
    if let Some(id) = driver {
        body[5..7].copy_from_slice(&id.to_be_bytes());
    }
    body
}

/// Checks a complete driver session and a predicted collision with a static wreck.
///
/// # Errors
///
/// Propagates an unexpected boarding, ignition, routing or delivery failure.
///
/// # Panics
///
/// Fails on a control grant, unauthenticated correction, disclosure to another
/// viewer, a response at the excluded distance boundary or an incorrect mask.
#[test]
fn private_wreck_authority() -> anyhow::Result<()> {
    let mut hub = parked(16)?;
    hub.sedan = super::sedan_tests::road()?.sedan;
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.5)?;
    let (b, mut bob) = member(&mut hub, "Bob", 8, 102.0)?;
    super::sedan_tests::board(&mut hub, a)?;
    let claim = collision(10, Some(4));
    let release = collision(10, None);
    assert!(hub.dispatch(a, &claim).is_err());
    hub.dispatch(
        a,
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/engine-start.bin"),
    )?;
    let start = Instant::now() + Duration::from_millis(10);
    hub.publish_sedan(start);
    hub.publish_sedan(start + Duration::from_millis(1501));
    assert_eq!(
        hub.sedan.as_ref().unwrap().controlled_driver().unwrap().0,
        a
    );
    assert!(hub.dispatch(a, &claim).is_err());
    // Drain the cabin and engine messages before scheduling the parked fleet.
    while alice.delivery.rx.try_recv().is_ok() {}
    while bob.delivery.rx.try_recv().is_ok() {}
    for _ in 0..4 {
        hub.publish_wrecks(start);
    }
    assert_eq!(hub.members[&a].wreck_refresh.len(), 16);
    while alice.delivery.rx.try_recv().is_ok() {}
    while bob.delivery.rx.try_recv().is_ok() {}
    // The control-only fixture has the same six-byte Server, -1 payload.
    let mut expected =
        include_bytes!("../../../../../../protocol/tests/fixtures/vehicles/control-server.bin")
            .to_vec();
    expected[3..5].copy_from_slice(&10_i16.to_be_bytes());
    expected[5..9].copy_from_slice(&100.5_f32.to_be_bytes());
    expected[9..13].copy_from_slice(&100.5_f32.to_be_bytes());
    expected[13..17].copy_from_slice(&0.1_f32.to_be_bytes());
    for report in [&claim, &release] {
        hub.dispatch(a, report)?;
        let response = alice.delivery.rx.try_recv()?;
        assert_eq!(&*response.body, expected.as_slice());
        assert!(matches!(response.mode, Mode::Ordered(Channel(0))));
        assert!(response.subject.is_none());
    }
    assert!(hub.dispatch(b, &claim).is_err());
    assert!(hub.dispatch(b, &release).is_err());
    assert!(hub.dispatch(a, &collision(10, Some(8))).is_err());
    assert!(hub.dispatch(a, &collision(254, Some(4))).is_err());
    // The last wreck's Manhattan distance is 15.5 + 0.5, exactly 16.
    assert!(hub.dispatch(a, &collision(25, Some(4))).is_err());
    let mut named = release.clone();
    named[5..7].copy_from_slice(&4_i16.to_be_bytes());
    assert!(hub.dispatch(a, &named).is_err());
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    assert_eq!(
        hub.vehicles.get(10).unwrap().position(),
        [100.5, 100.5, 0.0]
    );
    hub.leave(a);
    assert!(hub.dispatch(a, &claim).is_err());
    Ok(())
}

/// Coalesces duplicate requests and only publishes complete wrecks to nearby viewers.
///
/// # Errors
///
/// Propagates setup, validation, encoding and queue errors.
///
/// # Panics
///
/// Fails on an early packet, wrong channel, missing refresh or disclosure to a distant viewer.
#[test]
fn parked_visibility() -> anyhow::Result<()> {
    use protocol::{
        objects::VehicleId,
        vehicles::wrecks::{Model, Wreck},
    };
    let mut hub = parked(1)?;
    let (a, mut alice) = member(&mut hub, "A", 0, 100.5)?;
    let (b, bob) = member(&mut hub, "B", 4, 500.0)?;
    let expected = Wreck {
        id: VehicleId(10),
        model: Model::Suv,
        position: [100.5, 100.5],
        rotation: [-0.6, 0.8],
        color: [0.2, 0.5, 0.6],
        key_id: 17,
        mechanical_id: 23,
    }
    .encode()?;
    hub.dispatch(b, object!("vehicle-full"))?;
    assert!(alice.delivery.rx.is_empty());
    hub.publish_wrecks(Instant::now());
    let initial = alice.delivery.rx.try_recv()?;
    assert_eq!(&*initial.body, expected.as_slice());
    assert!(matches!(initial.mode, Mode::Ordered(Channel(0))));
    assert!(bob.delivery.rx.is_empty());
    for _ in 0..2 {
        hub.dispatch(a, object!("vehicle-full"))?;
    }
    hub.publish_wrecks(Instant::now());
    assert_eq!(&*alice.delivery.rx.try_recv()?.body, expected.as_slice());
    assert!(alice.delivery.rx.is_empty());
    hub.dispatch(a, object!("vehicle-full"))?;
    hub.index.upsert(a, [500.0, 100.0, 0.0], 13);
    hub.publish_wrecks(Instant::now());
    assert!(alice.delivery.rx.is_empty());
    hub.index.upsert(a, [100.5, 100.0, 0.0], 13);
    hub.visible_floor(a, Some([500.0, 100.0, 0.0]));
    hub.publish_wrecks(Instant::now());
    assert_eq!(&*alice.delivery.rx.try_recv()?.body, expected.as_slice());
    hub.dispatch(a, object!("vehicle-full"))?;
    hub.leave(a);
    hub.publish_wrecks(Instant::now());
    assert!(alice.delivery.rx.is_empty());
    Ok(())
}

/// A full vehicle strip has a separate per-tick envelope budget.
///
/// # Errors
///
/// Propagates invalid scene setup.
///
/// # Panics
///
/// Fails if the fifth wreck is lost, duplicated or sent early.
#[test]
fn parked_budget() -> anyhow::Result<()> {
    let mut hub = parked(5)?;
    let (_, observer) = member(&mut hub, "A", 0, 100.5)?;
    hub.publish_wrecks(Instant::now());
    assert_eq!(observer.delivery.rx.len(), 4);
    hub.publish_wrecks(Instant::now());
    hub.publish_wrecks(Instant::now());
    assert_eq!(observer.delivery.rx.len(), 5);
    Ok(())
}

/// Checks one-second refresh, coalescing, late ticks and visibility loss.
///
/// # Errors
///
/// Propagates invalid setup and unexpected delivery or encoding failures.
///
/// # Panics
///
/// Fails if a passenger message precedes publication or reaches a stale viewer.
#[test]
fn periodic_parked_refresh() -> anyhow::Result<()> {
    use protocol::{objects::VehicleId, vehicles::wrecks::empty_passengers};
    let mut hub = parked(1)?;
    let (a, mut viewer) = member(&mut hub, "A", 0, 100.5)?;
    let (_, far) = member(&mut hub, "B", 4, 500.0)?;
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    hub.publish_wrecks(start);
    assert_eq!(viewer.delivery.rx.try_recv()?.body[2], 69);
    hub.publish_wrecks(at(999));
    assert!(viewer.delivery.rx.is_empty());
    hub.publish_wrecks(at(1000));
    let report = viewer.delivery.rx.try_recv()?;
    assert_eq!(
        &*report.body,
        &empty_passengers(VehicleId(10), [100.5, 100.5])?
    );
    assert!(matches!(report.mode, Mode::Ordered(Channel(0))));
    hub.dispatch(a, object!("vehicle-full"))?;
    hub.publish_wrecks(at(2100));
    assert_eq!(viewer.delivery.rx.try_recv()?.body[2], 69);
    hub.publish_wrecks(at(3099));
    assert!(viewer.delivery.rx.is_empty());
    hub.publish_wrecks(at(9000));
    assert_eq!(viewer.delivery.rx.len(), 1);
    assert_eq!(viewer.delivery.rx.try_recv()?.body[2], 70);
    hub.index.upsert(a, [500.0, 100.0, 0.0], 13);
    hub.publish_wrecks(at(10000));
    hub.index.upsert(a, [100.5, 100.0, 0.0], 13);
    hub.publish_wrecks(at(12000));
    assert!(viewer.delivery.rx.is_empty() && far.delivery.rx.is_empty());
    Ok(())
}
