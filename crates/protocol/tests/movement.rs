//! Character motion and remote player removal from the reference joins.
mod coverage;

use protocol::{
    connected::OnlineId,
    movement::{Error, Motion, Update, player_data_request, player_timeout},
};

/// A710 with one idle variable and a synthetic position.
const IDLE: &[u8; 42] = include_bytes!("fixtures/movement-idle.bin");
/// A1640 with walking variables and zero prediction distance.
const WALK: &[u8; 47] = include_bytes!("fixtures/movement-walk.bin");
/// B789 with walking variables and a prediction distance of 2.5 tiles.
const PREDICT: &[u8; 47] = include_bytes!("fixtures/movement-predict.bin");
/// Frame 1546 with type one, idle animation, zero speed and zero distance.
const ZERO_SPEED: &[u8; 42] = include_bytes!("fixtures/movement-zero-speed.bin");
/// Frame 1552 with type one and a nonzero prediction during the idle animation.
const IDLE_PREDICT: &[u8; 42] = include_bytes!("fixtures/movement-idle-predict.bin");
/// Frame 1917 with a positive speed too small to predict one eighth of a tile.
const SHORT_STEP: &[u8; 47] = include_bytes!("fixtures/movement-short-step.bin");
/// Frame 11617 with a distinct synthetic waypoint in the walking report.
const PATH: &[u8; 55] = include_bytes!("fixtures/movement-path.bin");
/// N34811 with one idle variable and a distinct synthetic waypoint.
const IDLE_PATH: &[u8; 50] = include_bytes!("fixtures/movement-idle-path.bin");

/// Checks the common payload inherited by the two movement packet classes.
///
/// The ordinal substitution is synthetic and never adds coverage for ID 14.
///
/// # Errors
///
/// Propagates an unexpected difference between the two layouts.
///
/// # Panics
///
/// Fails on mismatched position, animation, framing or accepted spoofed slot.
#[test]
fn shared_motion_payload() -> Result<(), Error> {
    for source in [
        IDLE.as_slice(),
        WALK,
        PREDICT,
        ZERO_SPEED,
        IDLE_PREDICT,
        SHORT_STEP,
        PATH,
        IDLE_PATH,
    ] {
        let mut sample = source.to_vec();
        let expected = Motion::decode(source)?.encode(OnlineId(4))?;
        assert_eq!(
            Motion::decode_unreliable(source).unwrap_err(),
            Error::Message
        );
        sample[2] = 14;
        assert_eq!(
            Motion::decode_unreliable(&sample)?.encode(OnlineId(4))?,
            expected
        );
        for end in 0..sample.len() {
            assert!(Motion::decode_unreliable(&sample[..end]).is_err());
        }
        sample.push(0);
        assert!(Motion::decode_unreliable(&sample).is_err());
        sample.pop();
        sample[4] = 1;
        assert!(matches!(
            Motion::decode_unreliable(&sample),
            Err(Error::Slot)
        ));
    }
    Ok(())
}

/// Locates both run flags with and without a waypoint.
///
/// # Errors
///
/// Propagates an unexpected rejection of a fixture.
///
/// # Panics
///
/// Fails if another state bit is treated as running or the relay alters a bit.
#[test]
fn running_and_sprinting() -> Result<(), Error> {
    for (sample, offset) in [(IDLE.as_slice(), 31), (PATH.as_slice(), 39)] {
        assert!(!Motion::decode(sample)?.running());
        for flags in [8_u16, 16, 24, 0xffe7] {
            let mut body = sample.to_vec();
            body[offset..offset + 2].copy_from_slice(&flags.to_be_bytes());
            let motion = Motion::decode(&body)?;
            assert_eq!(motion.running(), flags != 0xffe7);
            assert_eq!(&motion.encode(OnlineId(4))?[5..], &body[5..]);
        }
    }
    Ok(())
}

/// Preserves the reported coordinates even with nonzero speed and prediction.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete sanitized update.
///
/// # Panics
///
/// Fails for a projected position, an incorrect floor or an accepted length change.
#[test]
fn current_positions() -> Result<(), Error> {
    let cases: [(&[u8], [f32; 3]); 8] = [
        (IDLE, [1200.5, 3400.5, 0.0]),
        (WALK, [1201.25, 3400.875, -1.0]),
        (PREDICT, [1201.75, 3401.125, 2.0]),
        (ZERO_SPEED, [1204.25, 3402.125, 0.0]),
        (IDLE_PREDICT, [1204.25, 3402.125, 0.0]),
        (SHORT_STEP, [1204.25, 3402.125, 0.0]),
        (PATH, [1204.25, 3402.125, 0.0]),
        (IDLE_PATH, [1204.25, 3402.125, 0.0]),
    ];
    for (body, position) in cases {
        assert_eq!(Update::decode(body)?.position, position);
        assert_eq!(Motion::decode(body)?.position(), position);
        coverage::record(body);
        for end in 0..body.len() {
            assert!(Update::decode(&body[..end]).is_err());
            assert!(Motion::decode(&body[..end]).is_err());
        }
        assert!(Update::decode(&[body, &[0]].concat()).is_err());
        assert!(Motion::decode(&[body, &[0]].concat()).is_err());
    }
    Ok(())
}

/// Verifies the idle path relay and rejects invalid distance, waypoint and variable data.
///
/// # Errors
///
/// Propagates an unexpected rejection of the N34811 input or its observer identity.
///
/// # Panics
///
/// Fails if the relay differs from N34813 or accepts inconsistent path data.
#[test]
fn idle_path_relay() -> Result<(), Error> {
    let remote = include_bytes!("fixtures/movement-remote-idle-path.bin");
    let motion = Motion::decode(IDLE_PATH)?;
    assert_eq!(motion.encode(OnlineId(4))?.as_slice(), remote);
    coverage::record(remote);
    for (offset, value) in [(30, 1), (41, 2), (42, 1)] {
        let mut body = *IDLE_PATH;
        body[offset] = value;
        assert!(Motion::decode(&body).is_err());
    }
    for (offset, value) in [(31, f32::NAN), (35, 65536.0), (43, f32::INFINITY)] {
        let mut body = *IDLE_PATH;
        body[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        assert_eq!(Motion::decode(&body), Err(Error::Field));
    }
    Ok(())
}

/// Rejects other envelopes, slots, prediction types, variable layouts and trailers.
///
/// # Panics
///
/// Fails if an unsupported or malformed update yields a usable position.
#[test]
fn unsupported_updates() {
    for (offset, value, error) in [
        (0, 0, Error::Message),
        (2, 14, Error::Message),
        (3, 1, Error::Slot),
        (4, 1, Error::Slot),
        (5, 2, Error::Unsupported),
        (30, 0, Error::Field), // B789's speed predicts much more than an eighth of a tile.
        (30, 255, Error::Field),
        (33, 255, Error::Field),
        (34, 0, Error::Field),
        (39, 1, Error::Field),
        (44, 1, Error::Unsupported),
        (44, 2, Error::Field),
        (46, 1, Error::Unsupported),
    ] {
        let mut body = *PREDICT;
        body[offset] = value;
        assert_eq!(Update::decode(&body), Err(error));
        assert_eq!(Motion::decode(&body), Err(error));
    }
    let mut body = *IDLE;
    body[30] = 1;
    assert_eq!(Update::decode(&body), Err(Error::Field));
    let mut body = *WALK;
    body[33] = 1;
    assert!(Update::decode(&body).is_err());
    let mut body = *PATH;
    body[30] = 1;
    assert_eq!(Motion::decode(&body), Err(Error::Field));
}

/// Checks world bounds and numerical validity throughout the message.
///
/// # Panics
///
/// Fails if invalid coordinates, motion or animation data survive decoding.
#[test]
fn invalid_readings() {
    for (offset, value) in [
        (6, -0.5),
        (6, f32::NAN),
        (10, 65536.0),
        (14, -33.0),
        (14, 32.0),
        (14, 1.5),
        (18, 4.0),
        (22, f32::NEG_INFINITY),
        (26, -0.5),
        (26, 0.0),
        (35, f32::NAN),
        (40, f32::INFINITY),
    ] {
        let mut body = *PREDICT;
        body[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        assert_eq!(Update::decode(&body), Err(Error::Field));
    }
    for (offset, value) in [
        (31, f32::NAN),
        (31, -1.0),
        (35, 65536.0),
        (35, f32::INFINITY),
    ] {
        let mut body = *PATH;
        body[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        assert_eq!(Motion::decode(&body), Err(Error::Field));
    }
}

/// Checks both observed PlayerTimeout IDs and the limits of the client player map.
///
/// # Errors
///
/// Propagates an encoder rejection of a valid OnlineID.
///
/// # Panics
///
/// Fails if the encoded body differs from the captures or accepts an invalid ID.
#[test]
fn timeout_envelopes() -> Result<(), Error> {
    for (id, body) in [
        (0, include_bytes!("fixtures/player-timeout.bin")),
        (4, include_bytes!("fixtures/player-timeout-remote.bin")),
    ] {
        assert_eq!(&player_timeout(OnlineId(id))?, body);
        coverage::record(body);
    }
    assert_eq!(player_timeout(OnlineId(1023))?, [0x86, 0, 105, 3, 255]);
    for id in [-1, 1024] {
        assert_eq!(player_timeout(OnlineId(id)), Err(Error::OnlineId));
    }
    Ok(())
}

/// Checks idle, walking and predicted reports from the two-player relay capture.
///
/// # Errors
///
/// Propagates an unexpected rejection of a sanitized report or valid ID.
///
/// # Panics
///
/// Fails if the observer receives a local slot, any altered animation
/// data or an invalid ID, or if a client can submit a remote identity.
#[test]
fn remote_motion() -> Result<(), Error> {
    let local = include_bytes!("fixtures/movement-peer-idle.bin");
    let remote = include_bytes!("fixtures/movement-remote-idle.bin");
    let motion = Motion::decode(local)?;
    assert_eq!(motion.encode(OnlineId(4))?.as_slice(), remote);
    coverage::record(local);
    coverage::record(remote);
    assert_eq!(Motion::decode(remote), Err(Error::Slot));
    // Both directions use zero for this sender in each pair of captured reports.
    for body in [
        include_bytes!("fixtures/movement-remote-walk.bin").as_slice(),
        include_bytes!("fixtures/movement-remote-predict.bin").as_slice(),
        include_bytes!("fixtures/movement-remote-path.bin").as_slice(),
        include_bytes!("fixtures/movement-remote-idle-predict.bin").as_slice(),
    ] {
        assert_eq!(Motion::decode(body)?.encode(OnlineId(0))?.as_slice(), body);
        coverage::record(body);
    }
    // Exercise the highest OnlineID separately from the captured examples.
    let path = Motion::decode(PATH)?.encode(OnlineId(1023))?;
    assert_eq!(&path[..5], &[0x86, 0, 13, 3, 255]);
    assert_eq!(&path[5..], &PATH[5..]);
    for id in [-1, 1024] {
        assert_eq!(motion.encode(OnlineId(id)), Err(Error::OnlineId));
    }
    Ok(())
}

/// Checks the identity request from both observers and its exact five-byte length.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete request.
///
/// # Panics
///
/// Fails for a wrong target or acceptance of a bad prefix, size or OnlineID.
#[test]
fn remote_requests() -> Result<(), Error> {
    for (id, body) in [
        (0, include_bytes!("fixtures/player-data-request.bin")),
        (4, include_bytes!("fixtures/player-data-request-remote.bin")),
    ] {
        assert_eq!(player_data_request(body)?, OnlineId(id));
        coverage::record(body);
        for end in 0..body.len() {
            assert!(player_data_request(&body[..end]).is_err());
        }
        assert_eq!(
            player_data_request(&[body.as_slice(), &[0]].concat()),
            Err(Error::Length)
        );
    }
    assert_eq!(player_data_request(&[0x86, 0, 15, 3, 255])?, OnlineId(1023));
    assert_eq!(
        player_data_request(&[0x86, 0, 105, 0, 4]),
        Err(Error::Message)
    );
    for [high, low] in [[0xff, 0xff], [4, 0]] {
        assert_eq!(
            player_data_request(&[0x86, 0, 15, high, low]),
            Err(Error::OnlineId)
        );
    }
    Ok(())
}
