//! Reference bytes and local bounds for the primary ConnectedPlayer response.
mod coverage;

use protocol::{
    character::{Benefits, Definitions, initial},
    connected::{Appearance, BareHandsId, ConnectedPlayer, GameTime, OnlineId, RemotePlayer},
    create::CreatePlayer,
    login::Error,
};

/// Changes only the ten verified safety bytes in owner and observer introductions.
///
/// # Errors
///
/// Propagates valid profile, notification and introduction encoding failures.
///
/// # Panics
///
/// Fails on an incorrect flag, timer, field boundary or accepted invalid timer.
#[test]
fn safety_in_introductions() -> Result<(), Error> {
    use protocol::connected::Safety;
    let local = new_player();
    let (save, definitions) = survivor()?;
    let appearance = Appearance::from_character(&save, &definitions)?;
    let remote = RemotePlayer {
        online_id: OnlineId(4),
        bare_hands: BareHandsId(101),
        position: [1201.5, 3400.25, 0.0],
        username: "Second",
        hours_survived: 0.125,
        appearance: &appearance,
    };
    let state = Safety {
        enabled: false,
        toggle: 1.5,
        ..Safety::default()
    };
    let observed = include_bytes!("fixtures/cooperative/safety-remote.bin");
    assert_eq!(state.notification(OnlineId(4))?, observed);
    let mut expected = local.encode()?;
    expected[286..296].copy_from_slice(&observed[5..]);
    assert_eq!(local.encode_with_safety(state)?, expected);
    let mut expected = remote.encode()?;
    // The sanitized remote account name is two bytes shorter than M3753.
    expected[468..478].copy_from_slice(&observed[5..]);
    assert_eq!(remote.encode_with_safety(state)?, expected);
    for timer in [-1.0, f32::NAN, f32::INFINITY] {
        assert!(
            local
                .encode_with_safety(Safety {
                    cooldown: timer,
                    ..state
                })
                .is_err()
        );
        assert!(
            remote
                .encode_with_safety(Safety {
                    toggle: timer,
                    ..state
                })
                .is_err()
        );
    }
    Ok(())
}

/// Returns the independent inputs corresponding to the sanitized A697 response.
fn new_player() -> ConnectedPlayer<'static> {
    ConnectedPlayer {
        online_id: OnlineId(0),
        bare_hands: BareHandsId(100),
        position: [1200.5, 3400.5, 0.0],
        username: "Tester",
        time: GameTime {
            nights_survived: 0,
            previous_hour: 9.0,
            hour: 9.0,
            day: 8,
            month: 6,
            year: 1993,
            frequency: 90000,
            last_wipe: 1_800_000_000,
        },
        hours_survived: 0.0,
    }
}

/// Compares complete local responses for a new survivor and one returning after a restart.
///
/// # Errors
///
/// Propagates an encoding failure for either valid set of inputs.
///
/// # Panics
///
/// Fails if any field differs from the sanitized A697 or B586 game bodies.
#[test]
fn local_replies() -> Result<(), Error> {
    let first = new_player();
    let second = ConnectedPlayer {
        bare_hands: BareHandsId(101),
        position: [1201.5, 3400.25, 0.0],
        username: "Second",
        time: GameTime {
            previous_hour: 0.0,
            frequency: 96000,
            last_wipe: 1_800_000_300,
            ..first.time
        },
        hours_survived: 0.125,
        ..first
    };
    for (reply, fixture) in [
        (first, include_bytes!("fixtures/connected-new.bin")),
        (second, include_bytes!("fixtures/connected-returning.bin")),
    ] {
        assert_eq!(reply.encode()?, fixture);
        coverage::record(fixture);
    }
    Ok(())
}

/// Checks the highest usable identity, variable-length UTF fields and a valid leap day.
///
/// # Errors
///
/// Propagates an unexpected encoder rejection.
///
/// # Panics
///
/// Fails if the recipient marker, ID, date or UTF length uses the wrong representation.
#[test]
fn recipient_fields() -> Result<(), Error> {
    let mut player = new_player();
    player.online_id = OnlineId(1023);
    player.time.year = 2000;
    player.time.month = 1;
    player.time.day = 28;
    player.username = "Aλ";
    let packet = player.encode()?;
    assert_eq!(&packet[..8], &[0x86, 0, 7, 0xff, 0xff, 0, 3, 0xff]);
    assert_eq!(&packet[36..40], &2000i32.to_be_bytes());
    assert_eq!(&packet[278..283], b"\0\x03A\xce\xbb");
    assert_eq!(&packet[379..384], b"\0\x03A\xce\xbb");
    Ok(())
}

/// Rejects identities outside the client map, malformed names and invalid saved values.
///
/// # Panics
///
/// Fails if invalid state can become a local ConnectedPlayer reply.
#[test]
fn invalid_state() {
    for id in [-1, 1024] {
        let mut player = new_player();
        player.online_id = OnlineId(id);
        assert_eq!(player.encode(), Err(Error::Index));
    }
    for username in ["", "A", "A\0B", &"X".repeat(33), &"🦀".repeat(17)] {
        let player = ConnectedPlayer {
            username,
            ..new_player()
        };
        assert_eq!(player.encode(), Err(Error::Field));
    }
    for position in [[f32::NAN, 1.0, 0.0], [1.0, 65536.0, 0.0], [1.0, 1.0, 32.0]] {
        let mut player = new_player();
        player.position = position;
        assert_eq!(player.encode(), Err(Error::Field));
    }
    for hours in [-1.0, f64::INFINITY, f64::NAN] {
        let mut player = new_player();
        player.hours_survived = hours;
        assert_eq!(player.encode(), Err(Error::Field));
    }
}

/// Validates the shared calendar and both fractional time samples.
///
/// # Panics
///
/// Fails on acceptance of an invalid date, negative night count or impossible clock.
#[test]
fn invalid_clock() {
    let time = new_player().time;
    for invalid in [
        GameTime { month: 12, ..time },
        GameTime { day: -1, ..time },
        GameTime {
            month: 1,
            day: 28,
            year: 1900,
            ..time
        },
        GameTime {
            nights_survived: -1,
            ..time
        },
        GameTime {
            previous_hour: f32::NAN,
            ..time
        },
        GameTime { hour: 24.0, ..time },
    ] {
        let mut player = new_player();
        player.time = invalid;
        assert_eq!(player.encode(), Err(Error::Field));
    }
}

/// Constructs a server save and dictionary from the sanitized A670 editor submission.
///
/// # Errors
///
/// Propagates an invalid editor fixture or an unsupported starting item.
fn survivor() -> Result<(Vec<u8>, Definitions), Error> {
    let request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    let mut definitions = Definitions::default();
    definitions
        .professions
        .insert(request.profession.to_owned(), Benefits::default());
    for (index, item) in request.worn.iter().enumerate() {
        let asset = if item.kind == "Belt2" {
            "Belt"
        } else {
            item.kind
        };
        let registry = i16::try_from(index).map_err(|_| Error::Index)?;
        definitions.clothing.insert(
            item.kind.to_owned(),
            (registry, asset.to_owned(), item.location.to_owned()),
        );
    }
    let bytes = initial(&request, [12.5, 23.5, 0.0], &definitions)?;
    Ok((bytes, definitions))
}

/// Compares an observer introduction with the second player's M3753 envelope.
///
/// # Errors
///
/// Propagates an unexpected rejection of a valid initial save or reply.
///
/// # Panics
///
/// Fails if any field differs, allowing independent iteration order in
/// the descriptor boost map and the XP map. Both have two distinct keys.
#[test]
fn remote_survivor() -> Result<(), Error> {
    let (saved, definitions) = survivor()?;
    let appearance = Appearance::from_character(&saved, &definitions)?;
    let remote = RemotePlayer {
        online_id: OnlineId(4),
        bare_hands: BareHandsId(101),
        position: [1201.5, 3400.25, 0.0],
        username: "Second",
        hours_survived: 0.125,
        appearance: &appearance,
    };
    let mut body = remote.encode()?;
    let captured = include_bytes!("fixtures/connected-remote.bin");
    // Ruzoid emits Strength then Fitness. The two stock hash maps put
    // Fitness first. Align complete key/value pairs for byte comparison.
    for start in [86, 558] {
        body[start..start + 27].rotate_left(14);
    }
    assert_eq!(body, captured);
    coverage::record(captured);
    let mut preferences =
        remote.encode_with_preferences(Default::default(), [0.25, 0.5, 0.0], [false, true])?;
    for start in [86, 558] {
        preferences[start..start + 27].rotate_left(14);
    }
    let mut expected = captured.to_vec();
    let offset = expected.len() - 31;
    expected[offset..offset + 14].copy_from_slice(b"\x3e\x80\0\0\x3f\0\0\0\0\0\0\0\0\x01");
    assert_eq!(preferences, expected);
    for value in [f32::NAN, f32::INFINITY, -0.5, 1.01] {
        assert!(
            remote
                .encode_with_preferences(Default::default(), [1.0, value, 0.0], [true, false])
                .is_err()
        );
    }
    let invalid = RemotePlayer {
        online_id: OnlineId(-1),
        ..remote
    };
    assert_eq!(invalid.encode(), Err(Error::Index));
    Ok(())
}

/// Rejects corrupt player records and stale or missing wardrobe definitions.
///
/// # Errors
///
/// Propagates an unexpected failure to construct the supported save.
///
/// # Panics
///
/// Fails if a private, malformed or misidentified field can reach an observer.
#[test]
fn invalid_appearance() -> Result<(), Error> {
    let (saved, mut definitions) = survivor()?;
    for end in 0..saved.len() {
        assert!(Appearance::from_character(&saved[..end], &definitions).is_err());
    }
    for body in [&[0; 32769][..], &[saved.as_slice(), &[0]].concat()] {
        assert!(Appearance::from_character(body, &definitions).is_err());
    }
    // Header, descriptor, human visual, inventory count, record length,
    // registry, item visual, stats, XP and the final equipment record.
    for offset in [0, 28, 133, 229, 235, 239, 247, 625, 3065, saved.len() - 1] {
        let mut damaged = saved.clone();
        damaged[offset] ^= 0x80;
        assert!(
            Appearance::from_character(&damaged, &definitions).is_err(),
            "offset {offset}"
        );
    }
    definitions.clothing.remove("Belt2");
    assert!(Appearance::from_character(&saved, &definitions).is_err());
    Ok(())
}
