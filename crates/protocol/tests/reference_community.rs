//! Independent synthetic wire examples for the Build 42.23.0 community layouts.
//!
//! None of these messages are captured data or count toward fixture coverage.

mod reference_support;

use protocol::reference::{
    Direction::{self, Client, Server},
    Value::{self, *},
    decode, encode,
};

/// Builds an example envelope with `id` and hexadecimal `payload` bytes.
///
/// Whitespace groups the bytes by field for review against the packet pages.
///
/// # Panics
///
/// Fails on an odd length or a non-hexadecimal digit in the test data.
fn message(id: u16, payload: &str) -> Vec<u8> {
    let mut body = vec![0x86];
    body.extend(id.to_be_bytes());
    for part in payload.split_ascii_whitespace() {
        assert_eq!(part.len() % 2, 0);
        for i in (0..part.len()).step_by(2) {
            body.push(u8::from_str_radix(&part[i..i + 2], 16).unwrap());
        }
    }
    body
}

/// Checks the golden `payload` and expected `fields` for `id` from `direction`.
///
/// # Panics
///
/// Fails if either codec diverges, any prefix is accepted or trailing bytes pass.
fn sample(id: u16, direction: Direction, payload: &str, fields: &[Value<'_>]) {
    let mut body = message(id, payload);
    assert!(
        matches!(decode(&body,direction), Ok(parsed) if parsed == fields),
        "decode {id}"
    );
    assert_eq!(encode(id, direction, fields).unwrap(), body, "encode {id}");
    for n in 0..body.len() {
        assert!(decode(&body[..n], direction).is_err(), "prefix {id} at {n}");
    }
    body.push(0);
    assert!(decode(&body, direction).is_err(), "trailing byte {id}");
    reference_support::record(id);
}

/// Distinguishes unsized inventory grants, inspection rows and sized editor items.
///
/// # Panics
///
/// An item cannot be decoded in its enclosing form or its framing changes.
#[test]
fn inventory() {
    sample(
        220,
        Server,
        "0005 0001 0002 ff 00000009 45 00000003 04 00004008 000141",
        &[
            I16(5),
            I16(1),
            I16(2),
            I8(-1),
            I32(9),
            U8(69),
            I32(3),
            U8(4),
            I32(0x4008),
            Utf("A"),
        ],
    );
    sample(221, Client, "ffff 000141", &[I16(-1), Utf("A")]);
    sample(
        221,
        Server,
        "0005 000141 00000001 3f800000 40000000
        000142 000143 0000000000000009 ffffffffffffffff 01 3f000000
        00000001 000144 000145 00",
        &[
            I16(5),
            Utf("A"),
            I32(1),
            F32(1.),
            F32(2.),
            Utf("B"),
            Utf("C"),
            I64(9),
            I64(-1),
            Bool(true),
            F32(0.5),
            I32(1),
            Utf("D"),
            Utf("E"),
            Bool(false),
        ],
    );
    sample(
        224,
        Client,
        "0005 0002 01 000141",
        &[I16(5), I16(2), Bool(true), Utf("A")],
    );
    sample(
        224,
        Client,
        "0005 0002 00 00000009",
        &[I16(5), I16(2), Bool(false), I32(9)],
    );
    sample(225, Client, "0005 00000009", &[I16(5), I32(9)]);
    sample(
        226,
        Client,
        "0005 00000008 0002 ff 00000009 00",
        &[I16(5), I32(8), I16(2), I8(-1), I32(9), U8(0)],
    );
    sample(
        227,
        Client,
        "0005 000141 000142 000143 000144 000145 05 ff000000",
        &[
            I16(5),
            Utf("A"),
            Utf("B"),
            Utf("C"),
            Utf("D"),
            Utf("E"),
            U8(5),
            I32(-16777216),
        ],
    );
}

/// Checks active cheat sets, a one-user directory and the PvP event table.
///
/// # Panics
///
/// An unknown flag, duplicated cheat or incomplete directory row passes.
#[test]
fn network_users() {
    sample(222, Client, "0001 00000001 03", &[I16(1), I32(1), U8(3)]);
    for id in [222, 303] {
        sample(
            id,
            Server,
            "0005 00000002 01 18",
            &[I16(5), I32(2), U8(1), U8(24)],
        );
    }
    sample(
        228,
        Server,
        "00 0000 0000 0000 0000 0000 0000 0000 0000 0000
        00000001 000141 000142 000143 000144 01 0000 000145 01 02
        00000003 00000004 00000005 01 0000 0000 0006",
        &[
            I8(0),
            Utf(""),
            Utf(""),
            Utf(""),
            Utf(""),
            Utf(""),
            Utf(""),
            Utf(""),
            Utf(""),
            Utf(""),
            I32(1),
            Utf("A"),
            Utf("B"),
            Utf("C"),
            Utf("D"),
            U8(1),
            Utf(""),
            Utf("E"),
            Bool(true),
            U8(2),
            I32(3),
            I32(4),
            I32(5),
            Bool(true),
            Utf(""),
            Utf(""),
            I16(6),
        ],
    );
    sample(229, Client, "01 00000000", &[Bool(true), I32(0)]);
    sample(
        229,
        Server,
        "00 00000001 000141 000142 000143 3f800000 40000000 00000000",
        &[
            Bool(false),
            I32(1),
            Utf("A"),
            Utf("B"),
            Utf("C"),
            F32(1.),
            F32(2.),
            F32(0.),
        ],
    );
    for id in [230, 236] {
        sample(id, Client, "", &[]);
    }
    for id in 231..=234 {
        sample(id, Client, "00 000141 000142", &[U8(0), Utf("A"), Utf("B")]);
    }
}

/// Checks role setup, movement and moderation records including live counters.
///
/// # Panics
///
/// A role, action or log field has an unexpected width or position.
#[test]
fn roles_and_logs() {
    sample(
        235,
        Server,
        "01 000141 000142 00000000 3f000000 00000000 3f800000
        00000002 02 00 61 01 000141 000141 000141 000141 000141 000141 000141 000141 000141",
        &[
            I8(1),
            Utf("A"),
            Utf("B"),
            F32(0.),
            F32(0.5),
            F32(0.),
            F32(1.),
            I32(2),
            I8(2),
            U8(0),
            U8(97),
            Bool(true),
            Utf("A"),
            Utf("A"),
            Utf("A"),
            Utf("A"),
            Utf("A"),
            Utf("A"),
            Utf("A"),
            Utf("A"),
            Utf("A"),
        ],
    );
    sample(237, Client, "00 000141", &[U8(0), Utf("A")]);
    sample(
        237,
        Client,
        "02 000141 000142 00000000 3f000000 00000000 3f800000 0001 000143",
        &[
            U8(2),
            Utf("A"),
            Utf("B"),
            F32(0.),
            F32(0.5),
            F32(0.),
            F32(1.),
            I16(1),
            Utf("C"),
        ],
    );
    sample(
        237,
        Client,
        "03 000141 000142",
        &[U8(3), Utf("A"), Utf("B")],
    );
    sample(237, Client, "04 ff 000141", &[U8(4), I8(-1), Utf("A")]);
    sample(238, Client, "000141", &[Utf("A")]);
    sample(
        238,
        Server,
        "000141 00000001 000141 000142 000143 000144 000145 00000003
        00000001 000146 00000004",
        &[
            Utf("A"),
            I32(1),
            Utf("A"),
            Utf("B"),
            Utf("C"),
            Utf("D"),
            Utf("E"),
            I32(3),
            I32(1),
            Utf("F"),
            I32(4),
        ],
    );
    for id in [239, 240] {
        sample(
            id,
            Client,
            "000141 000142 000143",
            &[Utf("A"), Utf("B"), Utf("C")],
        );
    }
    sample(
        241,
        Client,
        "000141 000142 00000004",
        &[Utf("A"), Utf("B"), I32(4)],
    );
}

/// Checks zones, faction edits, tickets and the distinct ban response row widths.
///
/// # Panics
///
/// A zone or moderation record uses the wrong reference or count.
#[test]
fn zones_and_moderation() {
    sample(
        244,
        Client,
        "01 01 3ff0000000000000 00000001 00000002 00000000 00000003 00000004
            000a416e696d616c5a6f6e65 000141 00000005",
        &[
            Bool(true),
            Bool(true),
            F64(1.),
            I32(1),
            I32(2),
            I32(0),
            I32(3),
            I32(4),
            Utf("AnimalZone"),
            Utf("A"),
            I32(5),
        ],
    );
    sample(
        242,
        Client,
        "00000001 00000002 ffffffff",
        &[I32(1), I32(2), I32(-1)],
    );
    sample(
        243,
        Server,
        "000141 000142 00000001 00000002 00000000 00000004 00000005 00000006",
        &[
            Utf("A"),
            Utf("B"),
            I32(1),
            I32(2),
            I32(0),
            I32(4),
            I32(5),
            I32(6),
        ],
    );
    sample(
        244,
        Server,
        "00 00000001 00000002 00000000 000141 00000003",
        &[Bool(false), I32(1), I32(2), I32(0), Utf("A"), I32(3)],
    );
    sample(
        244,
        Client,
        "01 00 3ff0000000000000",
        &[Bool(true), Bool(false), F64(1.)],
    );
    for id in [247, 248, 250] {
        sample(id, Client, "000141 000142", &[Utf("A"), Utf("B")]);
    }
    sample(251, Server, "000141", &[Utf("A")]);
    sample(
        254,
        Client,
        "0001 00 01",
        &[I16(1), Bool(false), Bool(true)],
    );
    sample(
        254,
        Server,
        "0005 01 00",
        &[I16(5), Bool(true), Bool(false)],
    );
    sample(256, Client, "000141 00000009", &[Utf("A"), I32(9)]);
    sample(258, Client, "00000009", &[I32(9)]);
    for id in [259, 260] {
        sample(id, Client, "", &[]);
    }
    sample(
        259,
        Server,
        "00000001 000141 000142 000143",
        &[I32(1), Utf("A"), Utf("B"), Utf("C")],
    );
    sample(
        260,
        Server,
        "00000001 000142 000143",
        &[I32(1), Utf("B"), Utf("C")],
    );
}

/// Checks trading, war transitions and chat references in the order sent.
///
/// # Panics
///
/// The peer, item, state or channel differs from the selected variant.
#[test]
fn trading_and_chat() {
    for id in [262, 263] {
        sample(id, Client, "0001 0009", &[I16(1), I16(9)]);
        sample(id, Server, "0005 0009", &[I16(5), I16(9)]);
    }
    for id in [264, 265] {
        sample(id, Client, "0001 0009 00000007", &[I16(1), I16(9), I32(7)]);
    }
    sample(
        264,
        Server,
        "0005 0009 00000008 0002 ff 00000007 00",
        &[I16(5), I16(9), I32(8), I16(2), I8(-1), I32(7), U8(0)],
    );
    sample(265, Server, "0005 0009 00000007", &[I16(5), I16(9), I32(7)]);
    sample(
        267,
        Client,
        "00000009 000141 00000004",
        &[I32(9), Utf("A"), I32(4)],
    );
    sample(
        268,
        Server,
        "00000009 000141 00000004 00000000000003e8",
        &[I32(9), Utf("A"), I32(4), I64(1000)],
    );
    sample(271, Server, "00000009 00000004", &[I32(9), I32(4)]);
    sample(276, Server, "0009", &[I16(9)]);
    sample(278, Server, "000141", &[Utf("A")]);
}

/// Checks claim position, invitation, membership, title and full group state.
///
/// # Panics
///
/// Membership counts, coordinates or optional fields drift from the examples.
#[test]
fn safehouses() {
    sample(
        279,
        Client,
        "00000009 000141 000142",
        &[I32(9), Utf("A"), Utf("B")],
    );
    sample(
        280,
        Server,
        "00000009 000141 000142 01",
        &[I32(9), Utf("A"), Utf("B"), Bool(true)],
    );
    for id in [281, 282, 284] {
        sample(id, Client, "00000009 000141", &[I32(9), Utf("A")]);
    }
    sample(
        283,
        Client,
        "00000009 000141 00",
        &[I32(9), Utf("A"), Bool(false)],
    );
    sample(285, Server, "00000009", &[I32(9)]);
    sample(
        286,
        Client,
        "0001 000141 3f800000 40000000 00000000",
        &[I16(1), Utf("A"), F32(1.), F32(2.), F32(0.)],
    );
    sample(
        288,
        Server,
        "000141 000142 0001 000143 00000001 00000002 00000003
        00000004 00000005 0001 000143",
        &[
            Utf("A"),
            Utf("B"),
            I16(1),
            Utf("C"),
            I32(1),
            I32(2),
            I32(3),
            I32(4),
            I32(5),
            I16(1),
            Utf("C"),
        ],
    );
}

/// Checks cell tables, event epochs, line of sight, radio and story commands.
///
/// # Panics
///
/// An event timestamp or debug argument differs from the declared form.
#[test]
fn diagnostics() {
    sample(289, Client, "04 0001 0002", &[U8(4), I16(1), I16(2)]);
    sample(290, Client, "01 0002", &[U8(1), I16(2)]);
    sample(290, Client, "02", &[U8(2)]);
    sample(
        290,
        Server,
        "01 0001 0002 0003 0004 0005 3f800000 0001 0006 0007 0008 0009",
        &[
            U8(1),
            I16(1),
            I16(2),
            I16(3),
            I16(4),
            I16(5),
            F32(1.),
            I16(1),
            I16(6),
            I16(7),
            I16(8),
            I16(9),
        ],
    );
    sample(
        290,
        Server,
        "02 0003 0001 0004 0005 3f800000",
        &[U8(2), I16(3), I16(1), I16(4), I16(5), F32(1.)],
    );
    sample(
        291,
        Client,
        "01 00000001 00000002 00000000",
        &[U8(1), I32(1), I32(2), I32(0)],
    );
    sample(296, Server, "01", &[Bool(true)]);
    sample(
        299,
        Client,
        "3f800000 40000000 00000000 00000001 000141",
        &[F32(1.), F32(2.), F32(0.), I32(1), Utf("A")],
    );
}

/// Checks health, bandage, bandage type and high stiffness bit in the same update.
///
/// # Panics
///
/// The mask consumes a field out of order or drops the highest tested bit.
#[test]
fn body_part_mask() {
    sample(
        298,
        Server,
        "0005 10 0000010000800003 42c80000 01 000141 3f000000",
        &[
            I16(5),
            U8(16),
            I64(0x10000800003),
            F32(100.),
            Bool(true),
            Utf("A"),
            F32(0.5),
        ],
    );
}

/// Checks script list addressing and three distinct container paths.
///
/// # Panics
///
/// Address flags, grouped instances or removal paths lose information.
#[test]
fn item_lists() {
    sample(
        300,
        Client,
        "00 00 000141 00 0001 00000003 00000008 0002 ff 00000009 00 0000000a 0000000b",
        &[
            Bool(false),
            Bool(false),
            Utf("A"),
            Bool(false),
            I16(1),
            I32(3),
            I32(8),
            I16(2),
            I8(-1),
            I32(9),
            U8(0),
            I32(10),
            I32(11),
        ],
    );
    sample(
        300,
        Client,
        "01 0005 00 000141 01 000142 0001 00000001 00000008 0002 ff 00000009 00",
        &[
            Bool(true),
            I16(5),
            Bool(false),
            Utf("A"),
            Bool(true),
            Utf("B"),
            I16(1),
            I32(1),
            I32(8),
            I16(2),
            I8(-1),
            I32(9),
            U8(0),
        ],
    );
    sample(
        300,
        Server,
        "00 01 0005 000141 00 0000",
        &[
            Bool(false),
            Bool(true),
            I16(5),
            Utf("A"),
            Bool(false),
            I16(0),
        ],
    );
    sample(
        305,
        Client,
        "07 0001 0001 00000009",
        &[U8(7), I16(1), I16(1), I32(9)],
    );
    sample(
        305,
        Client,
        "08 0001 00000009 0001 0000000a",
        &[U8(8), I16(1), I32(9), I16(1), I32(10)],
    );
    sample(
        305,
        Client,
        "09 00000001 00000002 ff 01 00000003 00000004 0001 0000000b",
        &[
            U8(9),
            I32(1),
            I32(2),
            I8(-1),
            I8(1),
            I32(3),
            I32(4),
            I16(1),
            I32(11),
        ],
    );
}

/// Exercises the occupancy handshake and energy, item and fluid resource payloads.
///
/// # Panics
///
/// An operation consumes another resource type or loses a component.
#[test]
fn entities() {
    sample(
        302,
        Server,
        "0000000000000001 000141 00 000141 02 01 000f 40000000
            05 01 02 03 04 3f800000 01 01 01 00 01 0c",
        &[
            I64(1),
            Utf("A"),
            U8(0),
            Utf("A"),
            U8(2),
            U8(1),
            U16(15),
            F32(2.),
            U8(5),
            I8(1),
            U8(2),
            U8(3),
            U8(4),
            F32(1.),
            Bool(true),
            I8(1),
            I8(1),
            I8(0),
            I8(1),
            U8(12),
        ],
    );
    sample(
        301,
        Client,
        "0000000000000001 ffff ffff 03ea",
        &[I64(1), I16(-1), I16(-1), I16(1002)],
    );
    sample(
        301,
        Server,
        "0000000000000001 ffff ffff 03e8 01 000141 0005",
        &[
            I64(1),
            I16(-1),
            I16(-1),
            I16(1000),
            Bool(true),
            Utf("A"),
            I16(5),
        ],
    );
    sample(
        301,
        Server,
        "0000000000000001 ffff ffff 03e9 01 0005 00",
        &[
            I64(1),
            I16(-1),
            I16(-1),
            I16(1001),
            Bool(true),
            I16(5),
            I8(0),
        ],
    );
    sample(
        302,
        Server,
        "0000000000000001 000141 07 000141 03 02 3fe0000000000000 01
        01 00 02 40000000 3f800000",
        &[
            I64(1),
            Utf("A"),
            U8(7),
            Utf("A"),
            U8(3),
            U8(2),
            F64(0.5),
            U8(1),
            Bool(true),
            Bool(false),
            I8(2),
            F32(2.),
            F32(1.),
        ],
    );
    sample(
        302,
        Server,
        "0000000000000001 000141 00 000141 01 03 40000000 01 0000",
        &[
            I64(1),
            Utf("A"),
            U8(0),
            Utf("A"),
            U8(1),
            U8(3),
            F32(2.),
            Bool(true),
            I16(0),
        ],
    );
}

/// Rejects invalid references, inconsistent lengths and unsupported variants.
///
/// # Panics
///
/// An invalid control or item record passes validation.
#[test]
fn invalid_inputs() {
    for (id, direction, payload) in [
        (220, Server, "0005 0001 0002 ff 00000009 40 04000000"),
        (222, Client, "0001 00000002 01 01"),
        (224, Client, "0005 0004 01 000141"),
        (226, Client, "0005 00000007 0002 ff 00000009 00"),
        (229, Server, "00 7fffffff"),
        (230, Server, ""),
        (231, Client, "06 000141 000142"),
        (
            235,
            Server,
            "ff 0000 0000 0000 0000 0000 0000 0000 0000 0000",
        ),
        (244, Client, "01 01 3ff0000000000000"),
        (262, Client, "0004 0009"),
        (267, Client, "00000009 000141 00000007"),
        (290, Server, "02 0001 ffff"),
        (298, Server, "0005 10 0000020000000000"),
        (
            300,
            Client,
            "00 00 000141 00 0001 00000000 00000008 0002 ff 00000009 00",
        ),
        (
            300,
            Server,
            "00 00 000141 00 0001 00000008 0002 ff 00000009 00",
        ),
        (301, Server, "0000000000000001 ffff ffff 03ea"),
        (
            302,
            Server,
            "0000000000000001 000141 00 000142 01 03 40000000 01 0000",
        ),
        (305, Client, "07 0001 ffff"),
    ] {
        assert!(
            decode(&message(id, payload), direction).is_err(),
            "rejected {id}"
        );
    }
}
