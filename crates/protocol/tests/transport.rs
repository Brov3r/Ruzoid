//! Independent expectations for sanitized Build 42.23.0 transport fixtures.
mod coverage;

use protocol::raknet::{
    Ack, Channel, ClientGuid, Control, DataFlag, Datagram, DatagramId, Delivery, Fragment, GroupId,
    Order, OrderIndex, Record, ReliableIndex, ServerGuid, SystemIndex, WireError,
};
use std::net::{Ipv4Addr, SocketAddrV4};

/// Sanitized server identity shared across offline replies.
const SERVER: ServerGuid = ServerGuid(0x0123456789abcdef_u64.to_be_bytes());
/// Sanitized client identity shared across both request types.
const CLIENT: ClientGuid = ClientGuid(*b"client01");
/// Server endpoint substituted in A3 and A8.
const LOCAL: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 1), 16261);
/// Client endpoint substituted in A4 and A7.
const PEER: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 2), 30000);
/// Sanitized address slots.
const SLOTS: [SocketAddrV4; 10] = [SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0); 10];

/// Checks `expected` against `bytes` in both directions, including exact boundaries.
/// Only `boundary` may also terminate a valid shorter batch.
///
/// # Panics
///
/// Panics if the fixture or any boundary differs from the declared layout.
fn check(bytes: &[u8], expected: Datagram<'_>, boundary: Option<usize>) {
    assert!(Datagram::decode(bytes).unwrap() == expected);
    assert_eq!(expected.encode().unwrap(), bytes);
    coverage::record(bytes);
    for end in 0..bytes.len() {
        assert_eq!(
            Datagram::decode(&bytes[..end]).is_ok(),
            Some(end) == boundary,
            "prefix {end}"
        );
    }
    let mut long = bytes.to_vec();
    long.push(0);
    assert!(Datagram::decode(&long).is_err());
}

/// Checks a complete control `body` against `expected` and rejects all partial bodies.
///
/// # Panics
///
/// Panics on a mismatched field, a wrong encoding or an accepted length error.
fn control(body: &[u8], expected: Control) {
    assert!(Control::decode(body).unwrap() == expected);
    assert_eq!(expected.encode(), body);
    coverage::record(body);
    for end in 0..body.len() {
        assert!(Control::decode(&body[..end]).is_err());
    }
    let mut long = body.to_vec();
    long.push(0);
    assert!(Control::decode(&long).is_err());
}

/// Builds the independent expected record for `body` at `reliable` and `index` on channel zero.
fn ordered(body: &[u8], reliable: u32, index: u32) -> Record<'_> {
    Record {
        delivery: Delivery::Ordered {
            reliable: ReliableIndex(reliable),
            order: Order {
                channel: Channel(0),
                index: OrderIndex(index),
            },
        },
        fragment: None,
        body,
    }
}

/// B1–2 and A3–4 preserve opaque identifiers, masked addresses and ports.
///
/// # Panics
///
/// Fails on any field or length mismatch with the four offline fixtures.
#[test]
fn offline_probes() {
    check(
        include_bytes!("fixtures/ping.bin"),
        Datagram::Ping {
            time: *b"pingtime",
            tail: *b"pingtail",
        },
        None,
    );
    check(
        include_bytes!("fixtures/pong.bin"),
        Datagram::Pong {
            time: *b"pingtime",
            server: SERVER,
        },
        None,
    );
    check(
        include_bytes!("fixtures/request2.bin"),
        Datagram::Request2 {
            server: LOCAL,
            client: CLIENT,
        },
        None,
    );
    check(
        include_bytes!("fixtures/reply2.bin"),
        Datagram::Reply2 {
            server: SERVER,
            client: PEER,
        },
        None,
    );
}

/// A5 and selected bodies from A8 and A19 verify the inner control layouts.
///
/// # Panics
///
/// Fails if a record or body diverges from its sanitized fields or boundaries.
#[test]
fn connection_and_voice() {
    let request = include_bytes!("fixtures/request.bin");
    control(
        &request[10..],
        Control::Request {
            client: CLIENT,
            time: *b"req-time",
        },
    );
    check(
        request,
        Datagram::Data {
            flag: DataFlag::Flag84,
            sequence: DatagramId(0),
            records: vec![Record {
                delivery: Delivery::Reliable(ReliableIndex(0)),
                fragment: None,
                body: &request[10..],
            }],
        },
        None,
    );
    control(
        include_bytes!("fixtures/incoming-body.bin"),
        Control::Incoming {
            server: LOCAL,
            addresses: SLOTS,
            echo: *b"srv-time",
            time: *b"cli-time",
        },
    );
    control(
        include_bytes!("fixtures/voice-request-body.bin"),
        Control::VoiceRequest([0; 4]),
    );
    control(
        include_bytes!("fixtures/voice-reply-body.bin"),
        Control::VoiceReply([0; 32]),
    );
}

/// The first and second connected peers receive different system indices.
///
/// # Panics
///
/// Fails on an incorrect index, endpoint, time, record header or message boundary.
#[test]
fn second_peer_acceptance() {
    for (accepted, index) in [
        (include_bytes!("fixtures/accepted.bin"), SystemIndex(0)),
        (
            include_bytes!("fixtures/accepted-second.bin"),
            SystemIndex(1),
        ),
    ] {
        control(
            &accepted[14..],
            Control::Accepted {
                client: PEER,
                index,
                addresses: SLOTS,
                echo: *b"req-time",
                time: *b"srv-time",
            },
        );
        check(
            accepted,
            Datagram::Data {
                flag: DataFlag::Flag84,
                sequence: DatagramId(0),
                records: vec![ordered(&accepted[14..], 0, 0)],
            },
            None,
        );
    }
}

/// A disabled voice reply and a channel close have distinct fixed layouts.
///
/// # Panics
///
/// Fails if the disabled settings, voice closure or either length check differs.
#[test]
fn voice_channel_controls() {
    control(
        include_bytes!("fixtures/voice-disabled-body.bin"),
        Control::VOICE_DISABLED,
    );
    control(
        include_bytes!("fixtures/voice-close-body.bin"),
        Control::VoiceClose,
    );
}

/// A9, A13 and A1677 verify the 8c flag, multiple bodies and ordered disconnect.
///
/// # Panics
///
/// Fails on incorrect record boundaries, time fields or counters.
#[test]
fn connected_controls() {
    let ping = include_bytes!("fixtures/connected-ping.bin");
    let pair = include_bytes!("fixtures/ping-pong.bin");
    let end = include_bytes!("fixtures/disconnect.bin");
    control(&ping[7..], Control::Ping(*b"pingtime"));
    control(&pair[7..16], Control::Ping(*b"srv-ping"));
    control(
        &pair[19..],
        Control::Pong {
            echo: *b"pingtime",
            time: *b"srv-time",
        },
    );
    control(&end[14..], Control::Disconnect);
    let plain = |body| Record {
        delivery: Delivery::Unreliable,
        fragment: None,
        body,
    };
    check(
        ping,
        Datagram::Data {
            flag: DataFlag::Flag8c,
            sequence: DatagramId(2),
            records: vec![plain(&ping[7..])],
        },
        None,
    );
    check(
        pair,
        Datagram::Data {
            flag: DataFlag::Flag84,
            sequence: DatagramId(1),
            records: vec![plain(&pair[7..16]), plain(&pair[19..])],
        },
        Some(16),
    );
    check(
        end,
        Datagram::Data {
            flag: DataFlag::Flag84,
            sequence: DatagramId(220),
            records: vec![ordered(&[21], 210, 29)],
        },
        None,
    );
}

/// Both ACK forms refer to inclusive datagram numbers in the reverse direction.
///
/// # Panics
///
/// Fails on an incorrect endpoint or acceptance of an invalid interval.
#[test]
fn acknowledgements() {
    check(
        include_bytes!("fixtures/ack.bin"),
        Datagram::Ack(Ack {
            first: DatagramId(0),
            last: DatagramId(0),
        }),
        None,
    );
    check(
        include_bytes!("fixtures/ack-range.bin"),
        Datagram::Ack(Ack {
            first: DatagramId(1),
            last: DatagramId(2),
        }),
        None,
    );
    for (offset, value) in [(2, 2), (3, 2), (4, 3), (7, 1)] {
        let mut bytes = *include_bytes!("fixtures/ack-range.bin");
        bytes[offset] = value;
        assert!(matches!(Datagram::decode(&bytes), Err(WireError::Ack)));
    }
    for (first, last, error) in [(3, 2, WireError::Ack), (0, 1 << 24, WireError::Index)] {
        assert_eq!(
            Datagram::Ack(Ack {
                first: DatagramId(first),
                last: DatagramId(last)
            })
            .encode(),
            Err(error)
        );
    }
}

/// A472–473 and A707 distinguish BE group fields from LE transport indices.
///
/// # Panics
///
/// Fails on any discrepancy in fragment headers, sizes or body boundaries.
#[test]
fn split_metadata() {
    let zeros = [0; 1432];
    for (bytes, sequence, reliable, index, len) in [
        (
            include_bytes!("fixtures/fragment-472.bin").as_slice(),
            296,
            278,
            0,
            1432,
        ),
        (
            include_bytes!("fixtures/fragment-473.bin").as_slice(),
            297,
            279,
            1,
            1195,
        ),
    ] {
        let record = Record {
            delivery: Delivery::Reliable(ReliableIndex(reliable)),
            fragment: Some(Fragment {
                count: 2,
                group: GroupId(4),
                index,
            }),
            body: &zeros[..len],
        };
        check(
            bytes,
            Datagram::Data {
                flag: DataFlag::Flag8c,
                sequence: DatagramId(sequence),
                records: vec![record],
            },
            None,
        );
    }
    let record = Record {
        delivery: Delivery::Ordered {
            reliable: ReliableIndex(483),
            order: Order {
                channel: Channel(10),
                index: OrderIndex(0),
            },
        },
        fragment: Some(Fragment {
            count: 2,
            group: GroupId(6),
            index: 0,
        }),
        body: &zeros,
    };
    check(
        include_bytes!("fixtures/fragment-707.bin"),
        Datagram::Data {
            flag: DataFlag::Flag8c,
            sequence: DatagramId(469),
            records: vec![record],
        },
        None,
    );
}

/// Malformed lengths, flags, counts and indices cannot cross a record boundary.
///
/// # Panics
///
/// Fails if malformed input is accepted or invalid output passes validation.
#[test]
fn invalid_records() {
    for (offset, value) in [(4, 0x10), (4, 0x41), (6, 1), (10, 255), (13, 1), (19, 2)] {
        let mut bytes = *include_bytes!("fixtures/fragment-472.bin");
        bytes[offset] = value;
        assert!(Datagram::decode(&bytes).is_err());
    }
    let mut bytes = *include_bytes!("fixtures/connected-ping.bin");
    bytes[6] = 0;
    assert!(matches!(Datagram::decode(&bytes), Err(WireError::Record)));
    let invalid = |record| {
        Datagram::Data {
            flag: DataFlag::Flag84,
            sequence: DatagramId(0),
            records: vec![record],
        }
        .encode()
    };
    assert_eq!(invalid(ordered(&[0; 1456], 0, 0)), Err(WireError::DataSize));
    assert_eq!(invalid(ordered(&[1], 0, 1 << 24)), Err(WireError::Index));
    assert_eq!(
        invalid(Record {
            body: &[1],
            delivery: Delivery::Unreliable,
            fragment: Some(Fragment {
                count: 2,
                group: GroupId(0),
                index: 0
            })
        }),
        Err(WireError::Fragment)
    );
}

/// Unsupported security and address layouts cannot be silently normalized.
///
/// # Panics
///
/// Fails if an invalid field does not produce its specific validation error.
#[test]
fn unsupported_layouts() {
    for (offset, error) in [
        (1, WireError::InvalidMagic),
        (25, WireError::AddressFamily),
        (32, WireError::UnsupportedMtu),
        (34, WireError::UnsupportedSecurity),
    ] {
        let mut bytes = *include_bytes!("fixtures/reply2.bin");
        bytes[offset] ^= 1;
        assert!(matches!(Datagram::decode(&bytes),Err(e) if e==error));
    }
    let mut request = *include_bytes!("fixtures/request.bin");
    request[27] = 1;
    assert!(matches!(
        Control::decode(&request[10..]),
        Err(WireError::UnsupportedSecurity)
    ));
    let mut accepted = *include_bytes!("fixtures/accepted-second.bin");
    accepted[24] = 6;
    assert!(matches!(
        Control::decode(&accepted[14..]),
        Err(WireError::AddressFamily)
    ));
    assert!(matches!(
        Control::decode(&[0x86, 0, 1]),
        Err(WireError::UnexpectedId)
    ));
}
