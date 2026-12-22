//! Independent synthetic layouts for simulation messages without preserved captures.

mod reference_support;

use Direction::{Client, Server};
use protocol::reference::{Direction, Error, Value, decode, encode};

/// Checks the complete `payload` for `id` in `sender` order, including all prefixes.
///
/// # Panics
///
/// Fails on a rejected example, different encoding or accepted partial or extended body.
fn check(id: u16, sender: Direction, payload: &[u8]) {
    let [hi, lo] = id.to_be_bytes();
    let mut body = vec![0x86, hi, lo];
    body.extend_from_slice(payload);
    let read = decode(&body, sender).unwrap_or_else(|e| panic!("ID {id}: {e}"));
    assert_eq!(encode(id, sender, &read).unwrap(), body);
    for end in 0..body.len() {
        assert!(
            decode(&body[..end], sender).is_err(),
            "ID {id} accepted prefix {end}"
        );
    }
    body.push(0);
    assert!(decode(&body, sender).is_err(), "ID {id} accepted suffix");
    reference_support::record(id);
}

/// Checks positional sounds and the distinct stop and start branches of a loop.
///
/// # Panics
///
/// Fails if a sound changes field order or a stop flag accepts a non-boolean value.
#[test]
fn sound_events() {
    let mut sound = b"\0\x03cue".to_vec();
    sound.extend([0; 12]);
    check(185, Server, &sound);
    sound.extend(0.5f32.to_be_bytes());
    check(181, Server, &sound);
    check(182, Server, &[0, 7, 2]);
    let mut firearm = b"\0\x03cue".to_vec();
    firearm.extend([0; 9]);
    let mut start = vec![0, 0, 4];
    start.extend(&firearm);
    firearm.extend([0, 4]);
    for data in [&mut start, &mut firearm] {
        data.extend(1f32.to_be_bytes());
        data.extend(3f32.to_be_bytes());
    }
    check(178, Server, &firearm);
    check(179, Client, &start);
    check(179, Server, &[1, 0, 4, 0]);
    assert!(decode(&[0x86, 0, 179, 1, 0, 4, 2], Server).is_err());
}

/// Exercises independent fixed-width samples for fire, weather, speech and alarms.
///
/// # Panics
///
/// Fails if an envelope loses a field, changes sender or accepts malformed values.
#[test]
fn environment() {
    for (id, len) in [
        (188, 43),
        (189, 12),
        (190, 0),
        (203, 30),
        (206, 32),
        (207, 16),
        (212, 8),
        (213, 14),
        (217, 16),
        (219, 8),
    ] {
        check(id, Server, &vec![0; len]);
    }
    check(204, Server, &[0; 13]);
    check(204, Client, &[1, 0, 2]);
    let alarm = [0x86, 0, 212, 0, 0, 1, 2, 0, 0, 0, 7];
    assert!(matches!(
        decode(&alarm, Server).unwrap().as_slice(),
        [Value::I32(258), Value::I32(7)]
    ));
    assert!(matches!(decode(&alarm, Client), Err(Error::Direction)));
    assert!(encode(212, Server, &[Value::I64(0)]).is_err());
    assert!(
        encode(
            213,
            Server,
            &[
                Value::I16(1),
                Value::F32(f32::NAN),
                Value::F32(0.),
                Value::F32(0.)
            ]
        )
        .is_err()
    );
    assert!(encode(212, Server, &[Value::Bytes(&vec![0; 1 << 20])]).is_err());
}

/// Builds a player or `zombie` reaction containing no candidates or optional names.
fn character(zombie: bool) -> Vec<u8> {
    let mut bytes = vec![0, 4, if zombie { 2 } else { 1 }];
    bytes.resize(if zombie { 17 } else { 41 }, 0);
    bytes
}

/// Exercises all six nested strike ordinals exclusively through ID 152.
///
/// # Panics
///
/// Fails on standalone dispatch, a mismatched weapon, an invalid count or a lost suffix.
#[test]
fn nested_strikes() {
    for kind in 153u16..=158 {
        let mut bytes = vec![0, 0, 0, 0, 0, 7, 1];
        bytes.extend(i32::from(kind).to_be_bytes());
        bytes.extend(character(false));
        bytes.extend([0, 0, 0, 7, 1]);
        bytes.extend([0; 21]);
        bytes.extend([1, 1, 1]);
        bytes.extend([0; 25]);
        match kind {
            153 => bytes.extend([0; 12]),
            154 => bytes.extend([0; 16]),
            155 | 158 => bytes.extend([0, 5]),
            _ => {
                bytes.extend(character(kind == 156));
                bytes.extend([0; 16]);
            }
        }
        check(152, Client, &bytes);
        check(152, Server, &bytes);
        let mut standalone = vec![0x86, 0, u8::try_from(kind).unwrap()];
        standalone.extend_from_slice(&bytes[11..]);
        assert!(matches!(
            decode(&standalone, Client),
            Err(Error::Unsupported)
        ));
        reference_support::record(kind);
        bytes[5] = 8;
        let mut mismatched = vec![0x86, 0, 152];
        mismatched.extend(bytes);
        assert!(decode(&mismatched, Client).is_err());
    }
}

/// Verifies extra damage, bite, fall and thump fields for each target category.
///
/// # Panics
///
/// Fails on an invalid reference width, misplaced flags or incorrect target choice.
#[test]
fn impacts() {
    let player = character(false);
    let zombie = character(true);
    check(159, Client, &[zombie.as_slice(), &player, &[0; 9]].concat());
    check(160, Server, &[&[0, 8][..], &player, &[0; 5]].concat());
    check(161, Server, &[0; 9]);
    check(162, Server, &[0; 18]);
    check(163, Client, &[&[0, 1][..], &[0; 18]].concat());
    for (id, target) in [(164, zombie), (165, player.clone()), (166, vec![0, 5])] {
        let mut impact = player.clone();
        impact.extend([0, 2]);
        impact.extend(target);
        impact.extend([0; 24]);
        if id != 166 {
            impact.extend([0; 16]);
        }
        check(id, Client, &impact);
    }
    check(173, Client, &[0; 12]);
    check(174, Client, &[0, 0]);
    check(175, Client, &[0, 3]);
    check(176, Server, &[0; 12]);
    assert!(decode(&[0x86, 0, 175, 0, 4], Client).is_err());
}

/// Checks independent, bounded tables and discriminated world object references.
///
/// # Panics
///
/// Fails if counts, sender-specific prefixes or nested lengths are misinterpreted.
#[test]
fn tables_and_objects() {
    check(186, Client, &[]);
    check(186, Server, &[0; 12]);
    check(196, Server, &[&[1][..], &[0; 20]].concat());
    check(197, Client, &[0; 16]);
    check(198, Server, b"\0\x01M\0\x01C\0");
    check(
        198,
        Client,
        b"\xff\0\x01M\0\x01C\x01\0\0\0\x01\0\0\x01K\x03\x01",
    );
    check(
        199,
        Server,
        &[2, 0, 3, 1, 0, 0, 0, 1, 0, 0, 1, 65, 2, 0, 0, 0, 0],
    );
    check(200, Server, &[&[0; 17][..], &[5, 0, 1, 65]].concat());
    let mut visual = vec![0; 22];
    visual.extend([0, 1, 1]);
    visual.extend([0; 6]);
    visual.extend([20, 30, 40]);
    visual.extend([0; 6]);
    check(202, Server, &visual);
    let mut nested = vec![0x86, 0, 199, 2, 0, 3, 1];
    for _ in 0..8 {
        nested.extend([0, 0, 0, 1, 0, 0, 1, 65, 2]);
    }
    nested.extend([0; 4]);
    assert!(matches!(decode(&nested, Client), Err(Error::Length)));
}

/// Checks both nested region lengths and the object-state terminator independently.
///
/// # Panics
///
/// Fails if inconsistent length fields or out-of-range indices are accepted.
#[test]
fn chunk_and_region() {
    let mut region = vec![0; 8];
    for value in [100i32, 1, 92, 253, 4, 5, 76, 0, 64] {
        region.extend(value.to_be_bytes());
    }
    region.extend([0; 64]);
    check(193, Server, &region);
    region[19] = 91;
    assert!(decode(&[&[0x86, 0, 193][..], &region].concat(), Server).is_err());
    let mut state = vec![0, 1, 0, 2, 0, 3, 0, 1, 0, 0, 0, 9, 0, 2, 42, 53, 255, 255];
    check(215, Server, &state);
    state[13] = 3;
    assert!(decode(&[&[0x86, 0, 215][..], &state].concat(), Server).is_err());
}
