//! Sanitized Build 42.23.0 chunk framing and object state responses.

mod coverage;

use protocol::{
    objects::{Object, Square},
    terrain::{LockState, object_locks, window_locks},
};

/// Matches single and paired doors and both orders of mixed object states.
///
/// # Errors
///
/// Propagates an unexpected encoder rejection.
///
/// # Panics
///
/// Fails on a mismatch with the sanitized bytes or an accepted state outside this subset.
#[test]
fn door_lock_snapshots() -> Result<(), protocol::login::Error> {
    let at = |x, y, index| Object {
        square: Square { x, y, z: 0 },
        index,
    };
    let door = |open, locked, locked_by_key, key_id| LockState::Door {
        open,
        locked,
        locked_by_key,
        key_id,
    };
    let closed = door(false, false, false, -1);
    let open = door(true, false, false, -1);
    let keyed = door(false, true, true, 1);
    let pane = LockState::Window(true);
    let pair = include_bytes!("fixtures/terrain-observed/door-pair.bin");
    let single = include_bytes!("fixtures/terrain-observed/door-locked.bin");
    assert_eq!(
        object_locks([1, 2], &[(at(9, 23, 2), closed), (at(10, 23, 2), open)])?,
        pair
    );
    assert_eq!(object_locks([1, 2], &[(at(15, 23, 3), keyed)])?, single);
    coverage::record(pair);
    coverage::record(single);
    assert_eq!(
        object_locks(
            [1, 2],
            &[
                (at(8, 18, 2), door(false, false, false, 1)),
                (at(11, 18, 2), pane)
            ]
        )?,
        include_bytes!("fixtures/terrain-observed/door-window.bin")
    );
    assert_eq!(
        object_locks([1, 2], &[(at(15, 22, 2), pane), (at(8, 23, 3), keyed)])?,
        include_bytes!("fixtures/terrain-observed/window-door.bin")
    );
    for bad in [
        door(true, true, true, 1),
        door(false, false, true, 1),
        door(false, false, false, -2),
    ] {
        assert!(object_locks([1, 2], &[(at(8, 16, 2), bad)]).is_err());
    }
    assert!(object_locks([1, 2], &[(at(8, 16, 2), pane), (at(8, 16, 3), closed)]).is_err());
    Ok(())
}

/// Checks exact single and mixed-index window-only responses and rejects conflicts.
///
/// # Panics
///
/// Fails on a mismatch with frames 3308 and 6272 or an accepted invalid list.
#[test]
fn window_lock_snapshots() {
    let entry = |x, y, index, locked| {
        (
            Object {
                square: Square { x, y, z: 0 },
                index,
            },
            locked,
        )
    };
    let first = entry(13, 17, 2, true);
    let second = entry(12, 20, 3, false);
    let single = include_bytes!("fixtures/terrain-observed/window-unlocked.bin");
    let pair = include_bytes!("fixtures/terrain-observed/window-pair.bin");
    assert_eq!(
        window_locks([1, 2], &[entry(10, 17, 2, false)]).unwrap(),
        single
    );
    assert_eq!(window_locks([1, 2], &[first, second]).unwrap(), pair);
    coverage::record(single);
    coverage::record(pair);
    assert!(window_locks([1, 2], &[]).is_err());
    assert!(window_locks([1, 2], &[first; 65]).is_err());
    assert!(window_locks([1, 2], &[second, first]).is_err());
    assert!(window_locks([1, 2], &[first, entry(13, 17, 3, false)]).is_err());
    assert!(window_locks([1, 2], &[entry(10, 17, 4, false)]).is_err());
    assert!(window_locks([0, 2], &[first]).is_err());
    let mut high = first;
    high.0.square.z = 1;
    assert!(window_locks([1, 2], &[high]).is_err());
}

use protocol::reference::{
    Direction::{Client, Server},
    Value::{self, Bytes, I16, I32},
    decode, encode,
};

/// Checks a complete server `body` against independent `fields` for `id`.
///
/// # Panics
///
/// Fails on a layout mismatch, accepted partial or extended body, wrong
/// direction or failure to record coverage for the sanitized message.
fn check(id: u16, body: &[u8], fields: &[Value<'_>]) {
    assert!(decode(body, Server).is_ok_and(|values| values == fields));
    assert_eq!(encode(id, Server, fields).unwrap(), body);
    assert!(decode(body, Client).is_err());
    for end in 0..body.len() {
        assert!(decode(&body[..end], Server).is_err(), "prefix {end}");
    }
    let mut extended = body.to_vec();
    extended.push(0);
    assert!(decode(&extended, Server).is_err());
    coverage::record(body);
}

/// Checks the final part of request 465 from frame 1310.
///
/// The 158 compressed bytes were zeroed. This checks only the framing.
///
/// # Panics
///
/// Fails if the captured header changes or an inconsistent slice is accepted.
#[test]
fn sent_chunk_final_part() {
    let body = include_bytes!("fixtures/terrain-observed/sent-chunk.bin");
    check(
        40,
        body,
        &[
            I32(465),
            I32(2),
            I32(1),
            I32(1158),
            I32(1000),
            I32(158),
            Bytes(&[0; 158]),
        ],
    );
    for (offset, value) in [(7, 3_i32), (11, 2), (15, 1159), (19, 999), (23, 159)] {
        let mut malformed = *body;
        malformed[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        assert!(decode(&malformed, Server).is_err(), "field at {offset}");
    }
}

/// Verifies both observed object orders and the door and window state bytes.
///
/// # Panics
///
/// Fails if local squares, class hashes, state boundaries or terminators change.
#[test]
fn door_and_window_states() {
    let door = I32(0x0020_97ce);
    let window = I32(i32::from_be_bytes([0x9a, 0x70, 0xc8, 0x10]));
    check(
        215,
        include_bytes!("fixtures/terrain-observed/door-window.bin"),
        &[
            I16(1),
            I16(2),
            I16(16),
            I16(2),
            door,
            I16(7),
            Bytes(&[0, 0, 0, 0, 0, 0, 1]),
            I16(19),
            I16(2),
            window,
            I16(1),
            Bytes(&[1]),
            I16(-1),
        ],
    );
    check(
        215,
        include_bytes!("fixtures/terrain-observed/window-door.bin"),
        &[
            I16(1),
            I16(2),
            I16(55),
            I16(2),
            window,
            I16(1),
            Bytes(&[1]),
            I16(56),
            I16(3),
            door,
            I16(7),
            Bytes(&[0, 1, 1, 0, 0, 0, 1]),
            I16(-1),
        ],
    );
}
