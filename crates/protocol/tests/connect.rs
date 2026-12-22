//! World entry, time responses and observer perk updates in Build 42.23.0.
mod coverage;

use protocol::{
    connect::{Incoming, RemotePerks, Request, time_sync_reply},
    connected::OnlineId,
    login::{Error, PlayerSlot},
};

/// Complete primary-slot request from the new and returning player joins.
const CONNECT: &[u8; 5] = include_bytes!("fixtures/connect-request.bin");
/// Initial client time sample after replacing the local clock reading.
const TIME: &[u8; 19] = include_bytes!("fixtures/connect-time.bin");
/// Matching server response with both clock readings replaced.
const TIME_REPLY: &[u8; 19] = include_bytes!("fixtures/connect-time-reply.bin");
/// Follow-up from the unmodified client with the preceding reply's server reading.
const RESAMPLE: &[u8; 19] = include_bytes!("fixtures/connect-time-resample.bin");
/// Slot and three starting perk levels.
const PERKS: &[u8; 16] = include_bytes!("fixtures/connect-perks.bin");
/// Empty equipped radio list.
const RADIO: &[u8; 8] = include_bytes!("fixtures/connect-radio.bin");

/// Verifies observer identity width and independent perk order in both M relays.
///
/// # Errors
///
/// Propagates an unexpected rejection of a sanitized relay.
///
/// # Panics
///
/// Fails on swapped levels, an invalid identity, a direction mismatch or
/// acceptance of noncanonical sizes and out-of-range fields.
#[test]
fn remote_perks() -> Result<(), Error> {
    for (body, strength, fitness) in [
        (include_bytes!("fixtures/connect-perks-m3154.bin"), 5, 2),
        (include_bytes!("fixtures/connect-perks-m7443.bin"), 2, 5),
    ] {
        let report = RemotePerks {
            player: OnlineId(4),
            sneak: 0,
            strength,
            fitness,
        };
        assert_eq!(RemotePerks::decode(body)?, report);
        assert_eq!(&report.encode()?, body);
        assert!(Incoming::decode(body).is_err());
        coverage::record(body);
        for end in 0..body.len() {
            assert!(RemotePerks::decode(&body[..end]).is_err());
        }
        assert!(RemotePerks::decode(&[body.as_slice(), &[0]].concat()).is_err());
        for (offset, byte) in [
            (0, 0),
            (2, 210),
            (3, 4),
            (3, 255),
            (5, 255),
            (12, 11),
            (16, 11),
        ] {
            let mut corrupted = *body;
            corrupted[offset] = byte;
            assert!(RemotePerks::decode(&corrupted).is_err());
        }
        for invalid in [
            RemotePerks {
                player: OnlineId(-1),
                ..report
            },
            RemotePerks {
                player: OnlineId(1024),
                ..report
            },
            RemotePerks {
                sneak: 11,
                ..report
            },
            RemotePerks {
                strength: 11,
                ..report
            },
            RemotePerks {
                fitness: 11,
                ..report
            },
        ] {
            assert!(invalid.encode().is_err());
        }
    }
    assert!(RemotePerks::decode(PERKS).is_err());
    Ok(())
}

/// Verifies each incoming envelope against its captured fields and exact length.
///
/// # Panics
///
/// Fails on a wrong packet, missing or extra byte accepted, or incorrect time echo.
#[test]
fn entry_messages() {
    let slot = PlayerSlot(0);
    let client_time = 0x0102_0304_0506_0708;
    let cases: [(&[u8], Incoming); 4] = [
        (TIME, Incoming::TimeSync { client_time }),
        (
            PERKS,
            Incoming::SyncPerks {
                slot,
                sneak: 0,
                strength: 5,
                fitness: 5,
            },
        ),
        (
            CONNECT,
            Incoming::PlayerConnect(Request { slot, width: 13 }),
        ),
        (RADIO, Incoming::SyncEquippedRadioFreq { slot }),
    ];
    for (body, expected) in cases {
        assert_eq!(Incoming::decode(body), Ok(expected));
        coverage::record(body);
        for end in 0..body.len() {
            assert!(Incoming::decode(&body[..end]).is_err());
        }
        assert!(Incoming::decode(&[body, &[0]].concat()).is_err());
    }
    assert_eq!(
        &time_sync_reply(client_time, 0x1112_1314_1516_1718),
        TIME_REPLY
    );
    coverage::record(TIME_REPLY);
}

/// A resample may retain a prior reading while supplying a new client timestamp.
///
/// # Panics
///
/// Fails if the saved server word changes, a valid retry fails, or an invalid
/// length, negative reading or future reading is accepted.
#[test]
fn cached_server_clock_on_resample() {
    let server = 0x1112_1314_1516_1718;
    let expected = Incoming::TimeSync {
        client_time: 0x2122_2324_2526_2728,
    };
    assert_eq!(&RESAMPLE[11..], &TIME_REPLY[11..]);
    assert_eq!(Incoming::decode_at(RESAMPLE, server), Ok(expected));
    assert_eq!(Incoming::decode_at(RESAMPLE, server + 1), Ok(expected));
    coverage::record(RESAMPLE);
    assert_eq!(Incoming::decode_at(RESAMPLE, server - 1), Err(Error::Field));
    let mut negative = *RESAMPLE;
    negative[11..].copy_from_slice(&(-1_i64).to_be_bytes());
    assert_eq!(Incoming::decode_at(&negative, server), Err(Error::Field));
    for end in 0..RESAMPLE.len() {
        assert!(Incoming::decode_at(&RESAMPLE[..end], server).is_err());
    }
    assert!(Incoming::decode_at(&[RESAMPLE.as_slice(), &[0]].concat(), server).is_err());
}

/// Uses the server's signed-byte interpretation before normalizing the width.
///
/// # Panics
///
/// Fails if a negative byte becomes a large width or either boundary moves.
#[test]
fn effective_grid_width() {
    for (encoded, expected) in [
        (0, 12),
        (12, 12),
        (20, 20),
        (21, 20),
        (127, 20),
        (128, 12),
        (255, 12),
    ] {
        let mut body = *CONNECT;
        body[4] = encoded;
        assert_eq!(Request::decode(&body).unwrap().width, expected);
    }
}

/// Rejects unsupported player slots, level reports, clock fields and radio counts.
///
/// # Panics
///
/// Fails if an invalid field or a message of another kind passes validation.
#[test]
fn invalid_entry_fields() {
    for body in [CONNECT.as_slice(), PERKS, RADIO] {
        for index in [1, 4, 255] {
            let mut other = body.to_vec();
            other[3] = index;
            assert_eq!(Incoming::decode(&other), Err(Error::Index));
        }
    }
    assert!(Incoming::decode(TIME_REPLY).is_err());
    assert!(Request::decode(PERKS).is_err());
    for offset in 0..3 {
        let mut wrong = *CONNECT;
        wrong[offset] ^= 1;
        assert!(Incoming::decode(&wrong).is_err());
    }
    for offset in [4, 8, 12] {
        for invalid in [-1_i32, 11, 256] {
            let mut levels = *PERKS;
            levels[offset..offset + 4].copy_from_slice(&invalid.to_be_bytes());
            assert_eq!(Incoming::decode(&levels), Err(Error::Field));
        }
    }
    for invalid in [-1_i32, 1, i32::MAX] {
        let mut radio = *RADIO;
        radio[4..].copy_from_slice(&invalid.to_be_bytes());
        assert!(Incoming::decode(&radio).is_err());
    }
}
