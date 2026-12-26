//! The radio directory, listener window and weather transmission share a channel.

use super::*;
use crate::udp::replication::Receivers;
use protocol::{
    character::{self, Benefits, Definitions},
    connected::Appearance,
    create::CreatePlayer,
};
use rusqlite::Connection;

/// Registers a radio receiver at `id` in `hub` from a sanitized character.
///
/// # Errors
///
/// Propagates creation or visual decoding failure.
fn receiver(
    hub: &mut Hub,
    id: i16,
) -> anyhow::Result<(SessionId, crate::udp::replication::Viewer)> {
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    request.worn.clear();
    let mut defs = Definitions::default();
    defs.professions
        .insert(request.profession.to_owned(), Benefits::default());
    let position = [100., 100., 0.];
    let bytes = character::initial(&request, position, &defs)?;
    let (person, viewer) = Presence::pair(
        OnlineId(id),
        "Listener",
        13,
        Appearance::from_character(&bytes, &defs)?,
        8,
    );
    let session = SessionId(u64::try_from(id)?);
    hub.enter(session, position, person);
    Ok((session, viewer))
}

/// Checks calibration, clocked delivery, private entry state and exhaustion after restart.
///
/// # Errors
///
/// Propagates storage, fixture, encoding and mailbox failures.
///
/// # Panics
///
/// Fails on a forged update, stale reading, unsolicited echo or repeated depletion.
#[test]
fn world_receivers() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let mut hub = Hub {
        radios: Receivers::load(&db, 17, Duration::ZERO)?,
        ..Hub::default()
    };
    let (a, mut alice) = receiver(&mut hub, 4)?;
    let (_, mut bob) = receiver(&mut hub, 8)?;
    hub.initial_radios(a);
    assert!(alice.delivery.rx.is_empty());
    db.execute_batch("INSERT INTO world_radios VALUES(17,10,12,0,1,0,0.75,0.25)")?;
    hub.radios = Receivers::load(&db, 17, Duration::ZERO)?;
    hub.initial_radios(a);
    let fixture = include_bytes!("../../../../../../protocol/tests/fixtures/social-power.bin");
    let reading = alice.delivery.rx.try_recv()?;
    assert_eq!(&*reading.body, fixture);
    assert!(matches!(reading.mode, Mode::Reliable));
    let switch = alice.delivery.rx.try_recv()?;
    assert_eq!(&*switch.body, social::radio_switch([10, 12, 0], 1, true)?);
    assert!(hub.dispatch(a, fixture).is_err());
    assert!(hub.dispatch(a, &switch.body).is_err());
    assert!(bob.delivery.rx.is_empty());
    for (ms, charge) in [(3750, 0.5), (11250, 0.0)] {
        hub.elapsed = Duration::from_millis(ms);
        hub.advance_radios();
        hub.advance_radios();
        for viewer in [&mut alice, &mut bob] {
            assert_eq!(
                &*viewer.delivery.rx.try_recv()?.body,
                social::power([10, 12, 0], 1, charge)?
            );
            if charge == 0.0 {
                assert_eq!(
                    &*viewer.delivery.rx.try_recv()?.body,
                    social::radio_switch([10, 12, 0], 1, false)?
                );
            }
            assert!(viewer.delivery.rx.is_empty());
        }
    }
    hub.radios = Receivers::load(&db, 17, hub.elapsed)?;
    hub.initial_radios(a);
    assert_eq!(
        &*alice.delivery.rx.try_recv()?.body,
        social::power([10, 12, 0], 1, 0.0)?
    );
    assert_eq!(
        &*alice.delivery.rx.try_recv()?.body,
        social::radio_switch([10, 12, 0], 1, false)?
    );
    hub.leave(a);
    hub.initial_radios(a);
    assert!(alice.delivery.rx.is_empty());
    Ok(())
}

/// Checks rejection of future calibrations and excessive rows in the selected world.
///
/// # Errors
///
/// Propagates database setup errors.
///
/// # Panics
///
/// Fails if another reset's data interfere or malformed storage is accepted.
#[test]
fn receiver_bounds() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    Receivers::load(&db, 17, Duration::ZERO)?;
    db.execute_batch("INSERT INTO world_radios VALUES(17,10,12,0,1,1000,0.75,0.25)")?;
    assert!(Receivers::load(&db, 17, Duration::ZERO).is_err());
    for index in 2..=5 {
        db.execute(
            "INSERT INTO world_radios VALUES(17,10,12,0,?1,0,0.75,0.25)",
            [index],
        )?;
    }
    assert!(Receivers::load(&db, 17, Duration::from_secs(2)).is_err());
    Receivers::load(&db, 18, Duration::ZERO)?;
    Ok(())
}

/// Checks the observed tuned report, medium selection, clock boundaries and unsolicited delivery.
///
/// # Errors
///
/// Propagates creation, routing, climate and mailbox errors.
///
/// # Panics
///
/// Fails on a false subscription, an extra broadcast or an incorrect bulletin field.
#[test]
fn station_clock() -> anyhow::Result<()> {
    let mut hub = Hub::default();
    let (a, mut alice) = receiver(&mut hub, 4)?;
    let (_, mut bob) = receiver(&mut hub, 8)?;
    let report =
        include_bytes!("../../../../../../protocol/tests/fixtures/social-listen-radio.bin");
    assert!(hub.set_station(0).is_err() && hub.set_station(u32::MAX).is_err());
    hub.set_station(96400)?;
    hub.dispatch(a, report)?;
    assert!(!hub.station.listening);
    hub.set_station(90000)?;
    let mut tv = *report;
    tv[8] = 1;
    hub.dispatch(a, &tv)?;
    assert!(!hub.station.listening);
    for _ in 0..2 {
        hub.dispatch(a, report)?;
    }
    assert!(hub.station.listening);
    hub.weather_radio(Duration::ZERO, Duration::from_secs(38), 17);
    assert!(!hub.station.listening);
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    let now = Duration::from_secs(225);
    let time = entry::clock(now, 90000, 0)?;
    let sky = entry::climate(&time, 17);
    let text = format!(
        "Local weather at 10h. Temperature {:.1} C. Relative humidity {:.0}%.",
        sky.temperature,
        sky.humidity * 100.
    );
    let expected = social::Wave {
        source: [0, 0],
        channel: 90000,
        text: &text,
        codes: "",
        color: [1.; 3],
        strength: -1,
        tv: false,
    }
    .encode()?;
    hub.weather_radio(Duration::from_secs(224), now, 17);
    hub.weather_radio(now, now, 17);
    for viewer in [&mut alice, &mut bob] {
        let reply = viewer.delivery.rx.try_recv()?;
        assert!(matches!(reply.mode, Mode::Reliable));
        assert_eq!(&*reply.body, expected);
        assert!(viewer.delivery.rx.is_empty());
    }
    Ok(())
}
