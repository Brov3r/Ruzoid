//! Ordered server map notifications from the live world owner.

use super::*;
use protocol::environment::ServerMap;
use world::{
    geometry::Coverage,
    vehicles::geometry::{CarNormal, MULDRAUGH_ROTATION},
};

/// Checks live width 15 at entry and its first eastbound grid change.
///
/// # Errors
///
/// Propagates fixture admission and missing delivery errors.
///
/// # Panics
///
/// Fails on a suppressed report, wrong width or the earlier width-13 boundary.
#[test]
fn fifteen_chunk_driver_grid() -> anyhow::Result<()> {
    let mut hub = Hub {
        coverage: Coverage::open(),
        ..Hub::default()
    };
    let (id, mut viewer) = member(&mut hub, "Driver", 0, 10774.)?;
    hub.members.get_mut(&id).unwrap().width = 15;
    for (x, expected) in [
        (10774.5, Some(10774_i32)),
        (10800.5, None),
        (10808.0, None),
        (10808.25, Some(10808)),
    ] {
        let car = CarNormal::new([x, 10262.125, 0.0], MULDRAUGH_ROTATION).unwrap();
        hub.members.get_mut(&id).unwrap().position = car.seat(0).unwrap().inside;
        hub.publish_grid();
        if let Some(tile) = expected {
            let update = viewer.delivery.rx.try_recv()?;
            assert!(matches!(update.mode, Mode::Ordered(Channel(4))));
            let mut body = vec![134, 0, 39, 0];
            body.extend(tile.to_be_bytes());
            body.extend(10262_i32.to_be_bytes());
            body.push(15);
            body.extend([1; 9]);
            body.extend([0; 4]);
            assert_eq!(&*update.body, body);
        }
        assert!(viewer.delivery.rx.is_empty());
    }
    Ok(())
}

/// Checks the sanitized N4124 frame on a position outside the base map.
///
/// # Errors
///
/// Propagates fixture admission and mailbox delivery failures.
///
/// # Panics
///
/// Fails on an uninitialized world, wrong slot, width, channel or duplicate grid.
#[test]
fn first_grid_uses_current_generation() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (session, mut viewer) = member(&mut hub, "Mapper", 0, 1200.)?;
    let position = [1200.9, 3400.25, 0.0];
    hub.members.get_mut(&session).unwrap().position = position;
    hub.publish_grid();
    assert!(viewer.delivery.rx.is_empty());
    hub.coverage = Coverage::open();
    hub.members.get_mut(&session).unwrap().width = 11;
    hub.publish_grid();
    assert!(viewer.delivery.rx.is_empty());
    hub.members.get_mut(&session).unwrap().width = 13;
    hub.publish_grid();
    let update = viewer.delivery.rx.try_recv()?;
    assert!(matches!(update.mode, Mode::Ordered(Channel(4))));
    let fixture = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/environment/39-n4124.bin"
    ));
    assert_eq!(&*update.body, fixture);
    hub.publish_grid();
    assert!(viewer.delivery.rx.is_empty());
    hub.leave(session);
    let (returning, mut second) = member(&mut hub, "Mapper", 4, 1200.)?;
    hub.members.get_mut(&returning).unwrap().position = position;
    hub.publish_grid();
    assert_eq!(&*second.delivery.rx.try_recv()?.body, fixture);
    assert!(viewer.delivery.rx.is_empty());
    Ok(())
}

/// Checks driver seat positions on both sides of a server cell boundary.
///
/// # Errors
///
/// Propagates admission, transport and map decoding failures.
///
/// # Panics
///
/// Fails if equal flags hide a grid change or motion within a grid repeats it.
#[test]
fn driver_moves_grid_when_minimum_changes() -> anyhow::Result<()> {
    let mut hub = Hub {
        coverage: Coverage::open(),
        ..Hub::default()
    };
    let (id, mut viewer) = member(&mut hub, "Driver", 0, 10774.)?;
    for (x, expected) in [
        (10774.5, Some(10774)),
        (10799.9, None),
        (10800., None),
        (10800.25, Some(10800)),
        (10802., None),
    ] {
        let car = CarNormal::new([x, 10262.125, 0.0], MULDRAUGH_ROTATION).unwrap();
        hub.members.get_mut(&id).unwrap().position = car.seat(0).unwrap().inside;
        hub.publish_grid();
        if let Some(tile) = expected {
            let update = viewer.delivery.rx.try_recv()?;
            assert_eq!(
                ServerMap::decode(&update.body)?,
                ServerMap {
                    center: [tile, 10262],
                    loaded: [true; 9]
                }
            );
        }
        assert!(viewer.delivery.rx.is_empty());
    }
    Ok(())
}

/// Checks corner flags and coalescing while a generation's mailbox is full.
///
/// # Errors
///
/// Propagates admission, delivery or decoding failures.
///
/// # Panics
///
/// Fails on reversed row order, premature acknowledgement or stale replay.
#[test]
fn grid_pressure_retains_latest_view() -> anyhow::Result<()> {
    let mut hub = Hub {
        coverage: Coverage::open(),
        ..Hub::default()
    };
    let (id, mut viewer) = member(&mut hub, "Walker", 0, 100.)?;
    let mailbox = &hub.members[&id].mailbox;
    for _ in 0..mailbox.tx.capacity() {
        assert!(mailbox.inventory(Arc::from([0_u8]), 0));
    }
    hub.publish_grid();
    hub.members.get_mut(&id).unwrap().position = [11504., 752., 0.];
    hub.publish_grid();
    assert!(hub.members[&id].last_grid.is_none());
    while let Ok(update) = viewer.delivery.rx.try_recv() {
        assert_eq!(&*update.body, [0]);
    }
    hub.publish_grid();
    let frame = viewer.delivery.rx.try_recv()?;
    assert_eq!(
        ServerMap::decode(&frame.body)?,
        ServerMap {
            center: [11504, 752],
            loaded: [false, false, false, false, true, true, false, true, true],
        }
    );
    hub.members.get_mut(&id).unwrap().position = [0., 4620., 0.];
    hub.publish_grid();
    let edge = viewer.delivery.rx.try_recv()?;
    assert_eq!(
        ServerMap::decode(&edge.body)?.loaded,
        [false, false, false, true, true, true, true, true, true]
    );
    let actor = hub.members.get_mut(&id).unwrap();
    actor.position = [1200., 3400., 0.];
    actor.changes = None;
    hub.publish_grid();
    assert!(viewer.delivery.rx.is_empty());
    Ok(())
}
