//! Independent synthetic wire examples for the offline 88 to 151 layouts.
//!
//! None of these examples represent captured traffic or gameplay support.

mod reference_support;

use protocol::reference::{
    Direction::{self, Client, Server},
    Error,
    Value::{self, *},
    decode, encode,
};

/// Checks the ordered `fields` against independent payload `blocks` for `id`
/// and sender `direction`, including every truncation and a trailing byte.
///
/// # Panics
///
/// Fails on any accepted malformed example, rejected positive case or
/// mismatch between wire fields and the expected payload.
fn check(id: u16, direction: Direction, blocks: &[&[u8]], fields: &[Value<'_>]) {
    let mut body = vec![0x86];
    body.extend(id.to_be_bytes());
    body.extend(blocks.concat());
    assert!(
        decode(&body, direction).unwrap() == fields,
        "field sequence for {id}"
    );
    assert_eq!(encode(id, direction, fields).unwrap(), body);
    for end in 0..body.len() {
        assert!(
            decode(&body[..end], direction).is_err(),
            "truncated {id} at {end}"
        );
    }
    body.push(0);
    assert!(decode(&body, direction).is_err(), "trailing byte for {id}");
    reference_support::record(id);
}

/// Tests local and online actors, zombie feeding, world effects and sleep.
///
/// # Panics
///
/// A local slot and an online identity become interchangeable or a field is lost.
#[test]
fn character_messages() {
    check(
        88,
        Server,
        &[&[63, 128, 0, 0, 64, 0, 0, 0, 1]],
        &[F32(1.), F32(2.), Bool(true)],
    );
    check(91, Client, &[&[2, 63, 0, 0, 0]], &[I8(2), F32(0.5)]);
    check(92, Client, &[&[0, 2, 1, 7, 4]], &[I16(2), I16(263), U8(4)]);
    check(93, Server, &[&[1, 2, 5]], &[I16(258), U8(5)]);
    check(
        95,
        Client,
        &[&[0; 12], &[0]],
        &[F32(0.), F32(0.), F32(0.), Bool(false)],
    );
    check(96, Server, &[&[1, 0]], &[I16(256)]);
    check(97, Client, &[&[0, 4, 0]], &[I16(4), U8(0)]);
    check(
        97,
        Server,
        &[
            &[0, 4, 1, 1, 63, 128, 0, 0],
            &[0; 4],
            &[0, 0, 0, 2],
            &[0; 12],
        ],
        &[
            I16(4),
            U8(1),
            Bool(true),
            F32(1.),
            F32(0.),
            I32(2),
            F32(0.),
            F32(0.),
            F32(0.),
        ],
    );
    check(
        97,
        Client,
        &[&[0, 4, 2, 0], &[0; 8], &[1, 3]],
        &[I16(4), U8(2), Bool(false), F32(0.), F32(0.), I16(259)],
    );
    check(98, Client, &[b"\x00\x03Map"], &[Utf("Map")]);
}

/// Tests service text, versioned settings and header-only state transitions.
///
/// # Panics
///
/// An empty response gains data or a service record changes layout.
#[test]
fn service_messages() {
    check(101, Server, &[&[63, 128, 0, 0]], &[F32(1.)]);
    for id in [103, 104, 108] {
        check(id, Server, &[], &[]);
    }
    check(
        107,
        Client,
        &[
            b"SAND",
            &[0, 0, 0, 253, 0, 0, 0, 6, 0, 0, 0, 1],
            b"\x00\x01K\x00\x01V\x00\x01P",
        ],
        &[
            Bytes(b"SAND"),
            I32(253),
            I32(6),
            I32(1),
            Utf("K"),
            Utf("V"),
            Utf("P"),
        ],
    );
    check(
        111,
        Server,
        &[&[0, 5, 0, 6, 0, 2, 1]],
        &[I16(5), I16(6), I16(2), Bool(true)],
    );
    check(
        112,
        Client,
        &[b"\x00\x01A\x00\x02Hi"],
        &[Utf("A"), Utf("Hi")],
    );
    check(
        114,
        Server,
        &[&[0, 0, 0, 1], b"\x00\x01K\x00\x01V"],
        &[I32(1), Utf("K"), Utf("V")],
    );
    check(
        115,
        Server,
        &[b"\x00\x03Key\x00\x00"],
        &[Utf("Key"), Utf("")],
    );
    check(116, Client, &[b"\x00\x01X"], &[Utf("X")]);
    check(
        116,
        Server,
        &[b"\x00\x01X", &[0, 0, 0, 3, 0, 0, 0, 128]],
        &[Utf("X"), I32(3), I32(128)],
    );
    check(119, Server, &[&[4, 0, 0, 0, 5]], &[U8(4), I32(5)]);
    check(119, Client, &[&[6, 0, 0, 0, 9]], &[U8(6), I32(9)]);
}

/// Tests construction, cancellation, acceptance and fishing status variants.
///
/// # Panics
///
/// A phase accepts a different branch or loses its arguments.
#[test]
fn actions() {
    check(
        123,
        Client,
        &[
            &[1, 1, 0, 2],
            &[0; 12],
            b"\x01\x00\x01S",
            &[0, 0, 0, 2],
            b"\x01\x00\x04Type\x01\x00\x01T\x01\x00\x09Arguments",
            &[4, 0, 0, 0, 1],
            b"\x01\x00\x01K\x05\x01",
        ],
        &[
            U8(1),
            U8(1),
            I16(2),
            F32(0.),
            F32(0.),
            F32(0.),
            Bool(true),
            Utf("S"),
            I32(2),
            U8(1),
            Utf("Type"),
            U8(1),
            Utf("T"),
            U8(1),
            Utf("Arguments"),
            U8(4),
            I32(1),
            U8(1),
            Utf("K"),
            U8(5),
            Bool(true),
        ],
    );
    check(123, Client, &[&[7, 0, 0, 0]], &[U8(7), U8(0), I16(0)]);
    check(
        123,
        Server,
        &[&[7, 2, 1, 1], &[0; 6], &[3, 232]],
        &[U8(7), U8(2), I16(257), I64(1000)],
    );
    check(
        124,
        Client,
        &[&[5, 1, 0, 2, 1, 0, 0, 0, 6], &[0; 12]],
        &[
            U8(5),
            U8(1),
            I16(2),
            U8(1),
            I32(6),
            F32(0.),
            F32(0.),
            F32(0.),
        ],
    );
    check(
        124,
        Server,
        &[&[5, 3, 1, 3, 12, 0, 0, 0, 0, 1]],
        &[U8(5), U8(3), I16(259), U8(12), Bool(false), I32(1)],
    );
}

/// Tests a standard version-253 item prefix with three subclass tails.
///
/// # Panics
///
/// A save length or conditional item field is read incorrectly.
#[test]
fn saved_items() {
    let ordinary = [0, 5, 255, 0, 0, 0, 8, 0];
    check(
        90,
        Client,
        &[
            &[0, 1, 63, 0, 0, 0],
            &[0; 20],
            &[0, 0, 0, 25],
            &ordinary,
            &[0; 8],
            &[64, 0, 0, 0, 9, 63, 128, 0, 0],
        ],
        &[
            I16(1),
            F32(0.5),
            F32(0.),
            F32(0.),
            F32(0.),
            F32(0.),
            F32(0.),
            I32(25),
            I16(5),
            I8(-1),
            I32(8),
            U8(0),
            F32(0.),
            F32(0.),
            U8(64),
            I32(9),
            F32(1.),
        ],
    );
    check(
        99,
        Server,
        &[
            &[1, 0, 7],
            &[0; 12],
            &[0, 0, 0, 18],
            &ordinary,
            &[32, 1, 5, 2, 1, 4, 3, 1, 0, 8],
        ],
        &[
            Bool(true),
            I16(7),
            F32(0.),
            F32(0.),
            F32(0.),
            I32(18),
            I16(5),
            I8(-1),
            I32(8),
            U8(0),
            U8(32),
            I8(1),
            U8(5),
            I8(2),
            I8(1),
            I8(4),
            I8(3),
            Bool(true),
            I16(8),
        ],
    );
    check(
        138,
        Server,
        &[
            &[0; 9],
            &[1, 0, 3, 0, 0, 0, 16],
            &ordinary,
            &[0, 1, 0, 0, 0, 0, 0, 30],
        ],
        &[
            I32(0),
            I32(0),
            I8(0),
            Bool(true),
            I16(3),
            I32(16),
            I16(5),
            I8(-1),
            I32(8),
            U8(0),
            I32(65536),
            I32(30),
        ],
    );
}

/// Tests item replacement, deletion, contested IDs, food properties and wetness.
///
/// # Panics
///
/// A group count, locator or instance property differs from the example.
#[test]
fn inventory_changes() {
    check(
        127,
        Server,
        &[&[7, 0, 9, 0, 0, 0, 2, 1, 0, 5, 255, 0, 0, 0, 8, 0]],
        &[
            U8(7),
            I16(9),
            I32(2),
            Bool(true),
            I16(5),
            I8(-1),
            I32(8),
            U8(0),
        ],
    );
    check(
        128,
        Server,
        &[&[8, 0, 7, 0, 0, 0, 5, 0, 1, 0, 0, 0, 11]],
        &[U8(8), I16(7), I32(5), I16(1), I32(11)],
    );
    check(
        135,
        Server,
        &[&[0, 2, 0, 0, 0, 6, 0, 0, 0, 7]],
        &[I16(2), I32(6), I32(7)],
    );
    check(
        136,
        Server,
        &[
            &[
                7, 0, 2, 0, 0, 0, 7, 0, 0, 0, 10, 0, 0, 0, 1, 63, 0, 0, 0, 0, 63, 128, 0, 0,
            ],
            &[1, 0, 4, 0, 4, 2],
            b"\x00\x01F",
            &[63, 0, 0, 0, 1, 64, 0, 0, 0],
        ],
        &[
            U8(7),
            I16(2),
            I32(7),
            I32(10),
            I32(1),
            F32(0.5),
            Bool(false),
            F32(1.),
            Bool(true),
            I32(262148),
            I8(2),
            Utf("F"),
            F32(0.5),
            Bool(true),
            F32(2.),
        ],
    );
}

/// Tests human corpse identity, dual tile locators and visual arrays.
///
/// # Panics
///
/// The repeated square or corpse ID differs or a visual loses its boundary.
#[test]
fn corpse_placement() {
    let regions = [0; 18];
    check(
        131,
        Server,
        &[
            &[0, 2, 4, 0, 9],
            &[0; 9],
            &[1, 11],
            &[0; 24],
            &[0, 0, 1, 0, 0, 2, 4, 1],
            &[0; 6],
            &[0; 4],
            &[18],
            &regions,
            &[18],
            &regions,
            &[18],
            &regions,
            &[0; 4],
            &[0; 9],
            &[2, 0],
            &[0; 13],
            &[0; 12],
            &[255; 4],
            &[0, 0],
        ],
        &[
            I16(2),
            U8(4),
            I16(9),
            I32(0),
            I32(0),
            I8(0),
            Bool(true),
            U8(11),
            F32(0.),
            F32(0.),
            F32(0.),
            F32(0.),
            F32(0.),
            I32(0),
            Bool(false),
            Bool(false),
            Bool(true),
            Bool(false),
            I16(2),
            U8(4),
            Bool(true),
            I32(0),
            Bool(false),
            U8(0),
            U8(0),
            U8(0),
            U8(0),
            U8(0),
            U8(18),
            Bytes(&regions),
            U8(18),
            Bytes(&regions),
            U8(18),
            Bytes(&regions),
            U8(0),
            Utf(""),
            U8(0),
            Bool(false),
            F32(0.),
            F32(0.),
            U8(2),
            Bool(false),
            F32(0.),
            U8(0),
            U8(0),
            Utf(""),
            Utf(""),
            Bool(false),
            Bool(false),
            Bool(false),
            I32(0),
            I32(0),
            I32(0),
            I32(-1),
            Bool(false),
            Bool(false),
        ],
    );
    check(
        133,
        Client,
        &[&[0, 2, 4, 0, 9, 2]],
        &[I16(2), U8(4), I16(9), U8(2)],
    );
}

/// Tests world changes, item rotation, clocks and activation.
///
/// # Panics
///
/// Clock flags, offsets or activation fields change their order.
#[test]
fn placement_and_activation() {
    let square = [0, 0, 0, 1, 0, 0, 0, 2, 255];
    check(
        130,
        Server,
        &[&[0; 12], b"\x00\x01S"],
        &[F32(0.), F32(0.), F32(0.), Utf("S")],
    );
    check(
        139,
        Client,
        &[&square, &[0, 7]],
        &[I32(1), I32(2), I8(-1), I16(7)],
    );
    check(
        140,
        Server,
        &[&[0, 3, 0, 0, 0, 7, 0, 0, 0, 0, 8, 0, 0, 0, 30, 0, 0, 0, 0, 1]],
        &[
            I16(3),
            I32(7),
            Bool(false),
            I32(8),
            I32(30),
            I32(0),
            Bool(true),
        ],
    );
    check(
        141,
        Client,
        &[&square, &[0, 0, 0, 7, 1]],
        &[I32(1), I32(2), I8(-1), I32(7), Bool(true)],
    );
    check(
        142,
        Server,
        &[
            &square,
            &[0, 0, 0, 6, 63, 0, 0, 0],
            &[0; 16],
            &[66, 180, 0, 0],
        ],
        &[
            I32(1),
            I32(2),
            I8(-1),
            I32(6),
            F32(0.5),
            F32(0.),
            F32(0.),
            F32(0.),
            F32(0.),
            F32(90.),
        ],
    );
    check(
        143,
        Client,
        &[&[0, 2, 0, 0, 0, 7, 1, 0, 0, 0, 1]],
        &[I16(2), I32(7), Bool(true), I32(1)],
    );
}

/// Tests global commands and nested ordinary table data with a missing-tag response.
///
/// # Panics
///
/// A table tag or conditional reply consumes the wrong number of bytes.
#[test]
fn tables() {
    check(
        144,
        Client,
        &[&[255, 2], b"\x00\x01S\x00\x01C\x00"],
        &[I8(-1), U8(2), Utf("S"), Utf("C"), Bool(false)],
    );
    check(
        144,
        Server,
        &[b"\x05\x00\x01S", &[0; 13]],
        &[U8(5), Utf("S"), I32(0), I32(0), I8(0), I32(0)],
    );
    check(
        145,
        Server,
        &[&[0; 9], &[0, 0, 0, 1], b"\x00\x00\x01K\x03\x01"],
        &[
            I32(0),
            I32(0),
            I8(0),
            I32(1),
            U8(0),
            Utf("K"),
            U8(3),
            Bool(true),
        ],
    );
    check(
        146,
        Client,
        &[&[4], &[0; 9], &[0, 2, 0, 1], &[0; 4]],
        &[U8(4), I32(0), I32(0), I8(0), I16(2), I16(1), I32(0)],
    );
    check(147, Server, &[b"\x00\x01T\x00"], &[Utf("T"), Bool(false)]);
    check(
        147,
        Client,
        &[
            b"\x00\x01T\x01",
            &[0, 0, 0, 1, 1, 63, 240],
            &[0; 6],
            &[2],
            &[0; 4],
        ],
        &[Utf("T"), Bool(true), I32(1), U8(1), F64(1.), U8(2), I32(0)],
    );
    check(148, Client, &[b"\x00\x01T"], &[Utf("T")]);
    check(
        150,
        Server,
        &[&[7, 0, 6, 0, 0, 0, 2], &[0; 4]],
        &[U8(7), I16(6), I32(2), I32(0)],
    );
}

/// Tests typed weapon properties, a serialized attachment and optional mod data.
///
/// # Panics
///
/// An attachment or optional property changes the weapon field order.
#[test]
fn weapon_fields() {
    check(
        151,
        Server,
        &[
            &[0, 3, 7, 0, 3, 0, 0, 0, 7],
            &[0, 0, 0, 4, 1, 1, 0, 0, 0, 2, 0, 0],
            &[64, 0, 0, 0],
            &[0; 4],
            &[0, 0, 0, 5],
            &[0; 16],
            &[0; 12],
            &[1, 0, 5, 255, 0, 0, 0, 8, 0, 1],
            &[0; 4],
        ],
        &[
            I16(3),
            U8(7),
            I16(3),
            I32(7),
            I32(4),
            Bool(true),
            Bool(true),
            I32(2),
            Bool(false),
            Bool(false),
            F32(2.),
            F32(0.),
            I32(5),
            I32(0),
            I32(0),
            I32(0),
            I32(0),
            F32(0.),
            F32(0.),
            F32(0.),
            I8(1),
            I16(5),
            I8(-1),
            I32(8),
            U8(0),
            Bool(true),
            I32(0),
        ],
    );
}

/// Rejects invalid targets, excessive counts, cross-direction messages and spoofed sizes.
///
/// # Panics
///
/// An invalid action or malformed saved item passes validation.
#[test]
fn rejects_inconsistent_fields() {
    for (id, sender, payload) in [
        (91, Client, &[4, 0, 0, 0, 0][..]),
        (92, Client, &[0, 2, 1, 7, 1]),
        (96, Client, &[0, 4]),
        (
            107,
            Client,
            &[83, 65, 78, 68, 0, 0, 0, 252, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0],
        ),
        (114, Server, &[0, 0, 4, 1]),
        (123, Client, &[7, 3, 0, 2]),
        (124, Server, &[7, 3, 0, 2, 64]),
        (135, Server, &[1, 1]),
        (143, Server, &[0, 2, 255, 255, 255, 255, 1, 0, 0, 0, 1]),
        (144, Server, &[2, 0, 1, 83, 0, 1, 67, 0]),
        (147, Client, &[0, 1, 84, 0]),
        (148, Server, &[0, 1, 84]),
    ] {
        let body = [&[0x86, 0, id], payload].concat();
        assert!(
            decode(&body, sender).is_err(),
            "unexpected success for {id}"
        );
    }
    let mut body = vec![0x86, 0, 99];
    body.extend([0; 15]);
    body.extend([0, 0, 0, 8, 0, 5, 255, 0, 0, 0, 8, 0, 0]);
    assert!(matches!(decode(&body, Server), Err(Error::Length)));
}
