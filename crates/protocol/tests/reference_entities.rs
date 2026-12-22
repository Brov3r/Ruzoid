//! Independent synthetic layouts for source-derived entity and vehicle codecs.
//!
//! These tests never record verified game coverage and never use credentials.

mod reference_support;

use protocol::reference::{
    Direction::{self, Client, Server},
    Error,
    Value::{self, *},
    decode, encode,
};

/// Checks the payload of `id` from `sender` against explicit field values.
///
/// `payload` excludes the game envelope. Every strict prefix and one
/// trailing byte must fail before recording this synthetic example.
///
/// # Panics
///
/// Fails on a mismatch with `expected`, an invalid boundary or a recording error.
fn check(id: u16, sender: Direction, payload: &[u8], expected: &[Value<'_>]) {
    let mut body = vec![0x86];
    body.extend(id.to_be_bytes());
    body.extend_from_slice(payload);
    assert!(
        decode(&body, sender).is_ok_and(|fields| fields == expected),
        "decode {id}"
    );
    assert!(
        encode(id, sender, expected).is_ok_and(|bytes| bytes == body),
        "encode {id}"
    );
    for n in 0..body.len() {
        assert!(decode(&body[..n], sender).is_err(), "partial {id} at {n}");
    }
    body.push(0);
    assert!(decode(&body, sender).is_err(), "trailing data for {id}");
    reference_support::record(id);
}

/// Checks the four comparison subtypes and the enrollment and challenge envelopes.
///
/// # Panics
///
/// Fails if direction-specific text, binary lengths or flags change.
#[test]
fn admission_and_content() {
    check(
        0,
        Client,
        b"\x00\x01\x00\x01a\x00\x01b\x00\x01c",
        &[I16(1), Utf("a"), Utf("b"), Utf("c")],
    );
    check(
        0,
        Server,
        &[0, 1, 1, 0, 1],
        &[I16(1), Bool(true), Bool(false), Bool(true)],
    );
    check(
        0,
        Client,
        &[0, 2, 0, 4, 0, 5, 0, 1, 12, 0, 2, 42, 49],
        &[
            I16(2),
            I16(4),
            I16(5),
            I16(1),
            Bytes(&[12]),
            I16(2),
            Bytes(&[42, 49]),
        ],
    );
    check(0, Server, &[0, 2, 0, 4, 1], &[I16(2), I16(4), Bool(true)]);
    check(
        0,
        Client,
        &[0, 3, 0, 2, 0, 1, 0, 1, b'x', 1, 32],
        &[I16(3), I16(2), I16(1), Utf("x"), I8(1), Bytes(&[32])],
    );
    check(
        0,
        Server,
        &[0, 3, 0, 2, 0, 1, b'x', 3],
        &[I16(3), I16(2), Utf("x"), I8(3)],
    );
    for sender in [Client, Server] {
        check(0, sender, &[0, 4, 0, 1, b'!'], &[I16(4), Utf("!")]);
    }
    check(
        10,
        Client,
        &[0, 1, 65, 0, 1, 66, 0, 1, 67, 0, 1, 68, 0, 0, 0, 1],
        &[Utf("A"), Utf("B"), Utf("C"), Utf("D"), I32(1)],
    );
    check(10, Server, &[0, 1, 65], &[Utf("A")]);
    check(11, Client, &[0, 1, 65, 0, 1, 66], &[Utf("A"), Utf("B")]);
    check(12, Server, &[], &[]);
}

/// Checks movement vectors, connection player references, attachments and actions.
///
/// # Panics
///
/// Fails on incorrect local or online IDs, flags or conditional targets.
#[test]
fn player_state() {
    let mut path = [0; 47];
    path[2] = 2;
    path[28..32].copy_from_slice(&[0x3f, 0x80, 0, 0]);
    path[38..40].copy_from_slice(&[1, 2]);
    path[44..].copy_from_slice(&[0, 255, 255]);
    for sender in [Client, Server] {
        check(
            14,
            sender,
            &path,
            &[
                I16(0),
                U8(2),
                F32(0.),
                F32(0.),
                F32(0.),
                F32(0.),
                F32(0.),
                F32(0.),
                I8(0),
                F32(1.),
                F32(0.),
                I16(0),
                U8(1),
                U8(2),
                F32(0.),
                Bool(false),
                I16(-1),
            ],
        );
        check(
            26,
            sender,
            &[0, 2, 0, 1, 65, 1, 1],
            &[I16(2), Utf("A"), U8(1), Bool(true)],
        );
        check(
            38,
            sender,
            &[1, 2, 0, 1, 65, 0, 1, 66],
            &[Bool(true), I8(2), Utf("A"), Utf("B")],
        );
    }
    check(
        20,
        Server,
        &[0, 4, 9, 63, 128, 0, 0, 0, 0, 0, 1, 0, 0, 0, 4],
        &[I16(4), I8(9), F32(1.), I32(1), I32(4)],
    );
    check(
        25,
        Client,
        &[2, 0, 1, 0, 1, 65, 0, 255, 255, 255, 255],
        &[U8(2), I16(1), Utf("A"), U8(0), I32(-1)],
    );
    check(
        25,
        Client,
        &[2, 0, 1, 0, 1, 65, 7, 0, 1, 0, 0, 0, 8],
        &[U8(2), I16(1), Utf("A"), U8(7), I16(1), I32(8)],
    );
    check(
        25,
        Server,
        &[2, 0, 4, 0, 1, 65, 0],
        &[U8(2), I16(4), Utf("A"), Bool(false)],
    );
    check(
        26,
        Client,
        &[0, 0, 0, 1, 65, 0, 0, 1, 66],
        &[I16(0), Utf("A"), U8(0), Utf("B")],
    );
    check(
        26,
        Server,
        &[0, 4, 0, 1, 65, 2, 63, 128, 0, 0],
        &[I16(4), Utf("A"), U8(2), F32(1.)],
    );
    check(
        33,
        Client,
        &[0, 0, 0, 0, 0, 8, 0, 0, 0, 16, 255, 3],
        &[I16(0), I32(8), I32(16), I8(-1), U8(3)],
    );
    check(
        33,
        Client,
        &[
            0, 0, 0, 0, 0, 8, 0, 0, 0, 16, 255, 5, 0, 0, 0, 9, 0, 0, 0, 17, 0,
        ],
        &[
            I16(0),
            I32(8),
            I32(16),
            I8(-1),
            U8(5),
            I32(9),
            I32(17),
            I8(0),
        ],
    );
    check(
        34,
        Server,
        &[0, 4, 1, 0, 0, 2, 188, 63, 0, 0, 0],
        &[I16(4), U8(1), I32(700), F32(0.5)],
    );
    check(37, Client, &[0, 1, 0, 4], &[I16(1), I16(4)]);
    check(
        54,
        Server,
        &[0, 4, 64, 0, 0, 0, 63, 0, 0, 0],
        &[I16(4), F32(2.), F32(0.5)],
    );
}

/// Checks nested forage tables and map streaming records.
///
/// # Panics
///
/// Fails on incorrect lengths, offsets, primitive tags or field order.
#[test]
fn forage_and_map() {
    check(
        29,
        Client,
        &[0, 1, 0, 1, 65, 64, 0, 0, 0],
        &[I16(1), Utf("A"), F32(2.)],
    );
    for id in [30, 32] {
        check(id, Client, &[0, 1, 0, 1, 66], &[I16(1), Utf("B")]);
    }
    check(
        31,
        Server,
        &[
            0, 4, 0, 1, 65, 0, 0, 0, 1, 0, 0, 1, 66, 2, 0, 0, 0, 1, 0, 0, 1, 67, 3, 1,
        ],
        &[
            I16(4),
            Utf("A"),
            I32(1),
            U8(0),
            Utf("B"),
            U8(2),
            I32(1),
            U8(0),
            Utf("C"),
            U8(3),
            Bool(true),
        ],
    );
    check(
        40,
        Server,
        &[
            0, 0, 0, 7, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 3, 234, 0, 0, 3, 232, 0, 0, 0, 2, 6, 9,
        ],
        &[
            I32(7),
            I32(2),
            I32(1),
            I32(1002),
            I32(1000),
            I32(2),
            Bytes(&[6, 9]),
        ],
    );
    check(
        44,
        Server,
        &[0, 0, 0, 2, 0, 0, 0, 9, 0, 0, 0, 11],
        &[I32(2), I32(9), I32(11)],
    );
}

/// Distinguishes an animal corpse from player and zombie inventory suffixes.
///
/// # Panics
///
/// Fails on an incorrect body reference, victim type or container layout.
#[test]
fn empty_corpse_inventory() {
    for (id, kind) in [(22, 1), (53, 2), (64, 3)] {
        let mut bytes = vec![0; 32];
        bytes[13..21].copy_from_slice(&[9, 4, 0, 7, kind, 255, 255, 0]);
        bytes[25] = 1;
        let mut expected = vec![
            F32(0.),
            F32(0.),
            F32(0.),
            I16(9),
            U8(4),
            I16(7),
            U8(kind),
            I16(-1),
            U8(0),
            F32(0.),
            Bool(true),
            F32(0.),
            I16(0),
        ];
        if id != 64 {
            bytes.extend([0, 1, 65, 1, 0, 0, 0, 0, 0, 0, 50, 0, 0]);
            expected.extend([
                Utf("A"),
                Bool(true),
                I16(0),
                Bool(false),
                I32(50),
                U8(0),
                U8(0),
            ]);
        }
        check(id, Server, &bytes, &expected);
    }
}

/// Checks that corpse attachments address the expanded group order.
///
/// # Panics
///
/// Fails if a valid second instance is lost or an absent third instance is accepted.
#[test]
fn corpse_attachment_indices() {
    let mut body = vec![0x86, 0, 22];
    let mut prefix = [0; 32];
    prefix[13..21].copy_from_slice(&[9, 4, 0, 7, 1, 255, 255, 0]);
    body.extend(prefix);
    body.extend([
        0, 1, 65, 1, 0, 1, 0, 0, 0, 2, 0, 0, 0, 8, 0, 2, 255, 0, 0, 0, 9, 0, 0, 0, 0, 10,
    ]);
    body.extend([0, 0, 0, 0, 50, 0, 1, 0, 4, b'B', b'e', b'l', b't', 0, 1]);
    let fields = decode(&body, Server).unwrap();
    assert!(matches!(
        fields.as_slice(),
        [
            ..,
            I32(10),
            Bool(false),
            I32(50),
            U8(0),
            U8(1),
            Utf("Belt"),
            I16(1)
        ]
    ));
    assert_eq!(encode(22, Server, &fields).unwrap(), body);
    *body.last_mut().unwrap() = 2;
    assert!(decode(&body, Server).is_err());
}

/// Checks simulation batches, observer prefixes and conditional fall and thump data.
///
/// # Panics
///
/// Fails on a missing or unexpected state block or object reference.
#[test]
fn zombies() {
    let mut payload = vec![0, 1, 0, 5, 0x71];
    payload.extend([0; 14]);
    payload.extend([2, 1, 63, 128, 0, 0, 1, 0, 7, 4, 1, 0, 4, 0, 0, 0, 8]);
    let mut fields = vec![
        I16(1),
        I16(5),
        U8(0x71),
        F32(0.),
        F32(0.),
        I32(0),
        I16(0),
        U8(2),
        I8(1),
        F32(1.),
        U8(1),
        I16(7),
        U8(4),
        U8(1),
        I16(4),
        I32(8),
    ];
    for id in [46, 47] {
        check(id, Client, &payload, &fields);
    }
    payload.insert(0, 1);
    fields.insert(0, Bool(true));
    for id in [48, 49] {
        check(id, Server, &payload, &fields);
    }
    check(50, Server, &[0, 2, 0, 3, 0, 5], &[I16(2), I16(3), I16(5)]);
    for sender in [Client, Server] {
        check(
            52,
            sender,
            &[0, 5, 63, 128, 0, 0, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            &[I16(5), F32(1.), F32(2.), F32(0.), F32(0.)],
        );
        check(
            56,
            sender,
            &[0, 5, 2, 1, 0, 2, 0, 0, 0, 8, 0, 0, 0, 16, 255],
            &[I16(5), U8(2), U8(1), I16(2), I32(8), I32(16), I8(-1)],
        );
    }
}

/// Checks animal requests, state placement, normal commands, genetics and event data.
///
/// # Panics
///
/// Fails on an incorrect entry boundary, count, predictor or resource field.
#[test]
fn animals() {
    let ids = [0, 0, 0, 1, 0, 8, 0, 0, 0, 2, 0, 4, 0, 5];
    let entries = [I32(1), I16(8), I32(2), I16(4), I16(5)];
    check(59, Server, &ids, &entries);
    let mut animal = vec![0, 1, 3, 4, 2, 0, 8];
    animal.extend([0; 26]);
    animal.extend([0, 0, 0, 11, 64, 0, 0, 0, 1, 2, 3, 100]);
    let fields = vec![
        U16(1),
        U8(3),
        U8(4),
        U8(2),
        I16(8),
        U8(0),
        F32(0.),
        F32(0.),
        F32(0.),
        F32(0.),
        F32(0.),
        F32(0.),
        I8(0),
        I32(11),
        F32(2.),
        I8(1),
        I8(2),
        I8(3),
        I8(100),
    ];
    for sender in [Client, Server] {
        check(60, sender, &animal, &fields);
        check(
            63,
            sender,
            &[
                0, 0, 2, 0, 4, 63, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 65, 1,
            ],
            &[
                U8(0),
                I16(2),
                I16(4),
                F32(1.),
                F32(0.),
                F32(0.),
                Utf("A"),
                Bool(true),
            ],
        );
    }
    let mut batch = vec![0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 9];
    batch.extend(animal);
    let mut expected = vec![I32(0), I32(0), I32(1), I16(9)];
    expected.extend(fields);
    for id in [61, 62] {
        check(id, Client, &ids, &entries);
        check(id, Server, &batch, &expected);
    }
    check(
        58,
        Client,
        &[
            5, 0, 0, 9, 0, 0, 255, 255, 0, 255, 255, 4, 0, 0, 0, 5, 0, 0, 0, 8, 0, 0, 0, 1, 255,
            255, 255, 255,
        ],
        &[
            U8(5),
            U8(0),
            I16(9),
            I16(0),
            I16(-1),
            U8(0),
            I16(-1),
            U8(4),
            I32(5),
            I32(8),
            I32(1),
            I32(-1),
        ],
    );
    let mut genes = vec![14, 0, 0, 9, 0, 0, 0, 1, 0, 0, 0, 12, 0, 1, 65];
    let mut values = vec![U8(14), U8(0), I16(9), I32(1), I32(12), Utf("A")];
    for flag in [1, 2] {
        genes.extend([0, 1, 66, 63, 0, 0, 0, 63, 128, 0, 0, flag, 0, 0]);
        values.extend([Utf("B"), F32(0.5), F32(1.), U8(flag), Utf("")]);
    }
    check(58, Server, &genes, &values);
}

/// Checks all supported track prefixes and the separate map removal shape.
///
/// # Panics
///
/// Fails on an incorrect sender, optional direction or timestamp.
#[test]
fn tracks() {
    check(65, Client, &[0, 1], &[I16(1)]);
    check(
        67,
        Server,
        &[0, 0, 0, 0, 8, 0, 0, 0, 9],
        &[Bool(false), I32(8), I32(9)],
    );
    for (id, mut bytes, mut fields) in [
        (65, vec![0, 4], vec![I16(4)]),
        (
            66,
            vec![0, 0, 0, 8, 0, 0, 0, 9, 255],
            vec![I32(8), I32(9), I8(-1)],
        ),
        (67, vec![1], vec![Bool(true)]),
    ] {
        bytes.extend([
            0, 1, 65, 0, 1, 66, 0, 0, 0, 8, 0, 0, 0, 9, 1, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 3, 232, 1,
        ]);
        fields.extend([
            Utf("A"),
            Utf("B"),
            I32(8),
            I32(9),
            Bool(true),
            I32(3),
            I64(1000),
            Bool(true),
        ]);
        check(id, Server, &bytes, &fields);
    }
}

/// Checks a minimal empty vehicle save, framed updates and two wheel samples.
///
/// # Panics
///
/// Fails if script-dependent fields leak into the supported subset or lengths change.
#[test]
fn vehicle_state() {
    let mut save = vec![0, 7];
    save.extend([0; 12]);
    save.extend([1, 33]);
    save.extend([0; 45]);
    save.extend([0, 1, 65]);
    // Skin, engine state, seven integer properties, flags, modes, no parts.
    save.extend([0; 42]);
    // Key states, rust, color and engine power.
    save.extend([0; 24]);
    save.extend([0, 7]);
    // Mechanical ID, alarm and key state, empty blood and towing lists,
    // regulator and history.
    save.extend([0; 37]);
    save.extend([0, 0, 0, 1, 0]);
    save.extend([0, 0, 0, 0, 255, 255]);
    save.extend([0, 58]);
    save.extend([0; 58]);
    save.push(255);
    let mut expected = vec![I16(7), F32(0.), F32(0.), F32(0.), Bool(true), U8(33)];
    expected.extend([F32(0.); 5]);
    expected.extend([I32(0), Bool(false)]);
    expected.extend([F32(0.); 5]);
    expected.extend([Utf("A"), I32(0), Bool(false)]);
    expected.extend([I32(0); 7]);
    expected.extend([
        I8(0),
        Bool(false),
        Bool(false),
        Bool(false),
        Bool(false),
        I8(0),
        I8(0),
        I16(0),
    ]);
    expected.extend([Bool(false); 4]);
    expected.extend([F32(0.); 4]);
    expected.extend([
        I32(0),
        I16(7),
        I32(0),
        Bool(false),
        F64(0.),
        Utf(""),
        F64(0.),
        Bool(false),
        I8(0),
        Bool(false),
        I32(0),
        F32(0.),
        Bool(false),
        Bool(false),
        Bool(false),
        I32(1),
        Bool(false),
        I32(0),
        I16(-1),
        I16(58),
        I64(0),
    ]);
    expected.extend([F32(0.); 12]);
    expected.extend([I16(0), U8(255)]);
    check(69, Server, &save, &expected);

    let mut update = vec![0, 7];
    update.extend([0; 12]);
    update.extend([8, 0, 0, 9, 1, 0, 5, 2, 0, 0, 0, 90, 255, 255]);
    check(
        70,
        Server,
        &update,
        &[
            I16(7),
            F32(0.),
            F32(0.),
            F32(0.),
            U16(2048),
            I16(9),
            U8(1),
            I16(5),
            U8(2),
            I32(90),
            U8(255),
            U8(255),
        ],
    );
    let mut motion = vec![0, 7, 0, 0, 0, 0, 0, 0, 3, 232];
    motion.extend([0; 52]);
    motion.extend([1, 0, 2]);
    motion.extend([0; 32]);
    motion.extend([64, 0, 0, 0]);
    let mut physics = vec![I16(7), I64(1000)];
    physics.extend([F32(0.); 13]);
    physics.extend([U8(1), I16(2)]);
    physics.extend([F32(0.); 8]);
    physics.push(F32(2.));
    for id in [71, 72] {
        for sender in [Client, Server] {
            check(id, sender, &motion, &physics);
        }
    }
}

/// Checks towing, authorization, seat transitions and loaded chunk masks.
///
/// # Panics
///
/// Fails on a missing vehicle, local slot or source and destination seat.
#[test]
fn passengers() {
    check(
        73,
        Server,
        &[0, 7, 0, 8, 0, 1, 65, 0, 1, 66],
        &[I16(7), I16(8), Utf("A"), Utf("B")],
    );
    check(74, Server, &[0, 7, 0, 8], &[I16(7), I16(8)]);
    check(77, Client, &[0, 7, 0, 4, 1], &[I16(7), I16(4), Bool(true)]);
    check(
        79,
        Client,
        &[0, 0, 0, 1, 0, 0, 0, 8, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 3],
        &[I32(1), I32(8), I32(9), I64(3)],
    );
    check(
        80,
        Server,
        &[
            0, 7, 0, 0, 0, 1, 0, 0, 0, 8, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 3,
        ],
        &[I16(7), I32(1), I32(8), I32(9), I64(3)],
    );
    for sender in [Client, Server] {
        check(
            78,
            sender,
            &[0, 7, 0, 0, 0, 1, 0, 1, 65],
            &[I16(7), I32(1), Utf("A")],
        );
        for id in [81, 82] {
            check(
                id,
                sender,
                &[0, 7, 0, 2, 0, 0, 0, 1],
                &[I16(7), I16(2), I32(1)],
            );
        }
        check(
            83,
            sender,
            &[0, 7, 0, 2, 0, 0, 0, 1, 0, 0, 0, 3],
            &[I16(7), I16(2), I32(1), I32(3)],
        );
    }
}

/// Checks the initial sound state, deletion and a sparse change mask.
///
/// # Panics
///
/// Fails if any field moves across the initial or incremental layout.
#[test]
fn sound_sources() {
    let mut bytes = vec![0, 7, 0, 1, 65];
    bytes.extend([0; 12]);
    bytes.extend([1, 0, 2, 3, 232, 5, 2, 95, 85, 0, 1, 66, 1, 2, 3, 4]);
    check(
        84,
        Server,
        &bytes,
        &[
            I16(7),
            Utf("A"),
            F32(0.),
            F32(0.),
            F32(0.),
            U8(1),
            U16(2),
            I16(1000),
            I8(5),
            I8(2),
            I8(95),
            I8(85),
            Utf("B"),
            I8(1),
            I8(2),
            I8(3),
            U8(4),
        ],
    );
    check(85, Server, &[0, 7], &[I16(7)]);
    check(
        86,
        Server,
        &[0, 7, 16, 32, 255, 4],
        &[I16(7), U16(0x1020), I8(-1), U8(4)],
    );
}

/// Rejects invalid senders, excessive counts, unknown forms and inconsistent lengths.
///
/// # Panics
///
/// Fails if a malformed record is decoded or accepted for encoding.
#[test]
fn invalid_entities() {
    assert!(matches!(
        decode(&[0x86, 0, 12], Client),
        Err(Error::Direction)
    ));
    assert!(matches!(
        decode(&[0x86, 0, 38, 1, 255], Client),
        Err(Error::Length)
    ));
    assert!(matches!(
        decode(&[0x86, 0, 50, 255, 255], Server),
        Err(Error::Length)
    ));
    assert!(matches!(
        decode(&[0x86, 0, 44, 0, 0, 16, 1], Server),
        Err(Error::Length)
    ));
    assert!(decode(&[0x86, 0, 0, 0, 2, 0, 0, 0, 10], Client).is_err());
    assert!(decode(&[0x86, 0, 33, 0, 0, 0, 0, 0, 8, 0, 0, 0, 9, 0, 4], Client).is_err());
    assert!(encode(37, Client, &[I16(4), I16(9)]).is_err());
    assert!(
        encode(
            40,
            Server,
            &[
                I32(7),
                I32(2),
                I32(1),
                I32(1002),
                I32(999),
                I32(2),
                Bytes(&[1, 2])
            ]
        )
        .is_err()
    );
    assert!(encode(61, Server, &[I32(0), I32(1), I32(0)]).is_err());
    assert!(
        encode(
            70,
            Server,
            &[
                I16(1),
                F32(0.),
                F32(0.),
                F32(0.),
                U16(8),
                I16(4),
                Bool(true),
                Bool(true),
                U8(0),
                U8(255)
            ]
        )
        .is_err()
    );
    assert!(encode(86, Server, &[I16(7), U16(0x8000)]).is_err());
}
