//! Sanitized native no-Steam fixtures, including controlled packet loss.
mod coverage;

use protocol::raknet::{
    Ack, Control, Datagram, DatagramId, Delivery, Mtu, Refusal, SequenceIndex, ServerGuid,
};

/// Includes one local reference packet by `name`.
macro_rules! wire {
    ($name:literal) => {
        include_bytes!(concat!("fixtures/", $name, ".bin")).as_slice()
    };
}

/// Checks `bytes`, every truncation and one extra byte. Returns the decoded packet.
///
/// # Panics
///
/// Fails on any boundary mismatch or byte difference after encoding with `mtu`.
fn checked(bytes: &[u8], mtu: Mtu) -> Datagram<'_> {
    let (packet, size) = Datagram::decode_with_mtu(bytes).unwrap();
    assert_eq!(size, mtu);
    assert_eq!(packet.encode_with_mtu(size).unwrap(), bytes);
    coverage::record(bytes);
    for end in 0..bytes.len() {
        if end != 548 || bytes.first() != Some(&5) {
            assert!(
                Datagram::decode_with_mtu(&bytes[..end]).is_err(),
                "prefix {end}"
            );
        }
    }
    let mut longer = bytes.to_vec();
    longer.push(0);
    assert!(Datagram::decode_with_mtu(&longer).is_err());
    packet
}

/// Verifies missing and received intervals without expanding them.
///
/// # Panics
///
/// Fails if any missing or acknowledged number differs from the injected gaps.
#[test]
fn feedback() {
    let range = |a, b| Ack {
        first: DatagramId(a),
        last: DatagramId(b),
    };
    for (bytes, expected) in [
        (wire!("nack"), range(2, 2)),
        (wire!("nack-range"), range(7, 8)),
    ] {
        assert!(checked(bytes, Mtu::Large) == Datagram::Nack(vec![expected]));
    }
    assert!(
        checked(wire!("ack-list"), Mtu::Large)
            == Datagram::Acks(vec![range(3, 3), range(5, 6), range(9, 9), range(13, 14)])
    );
    for bytes in [
        &[0xa0, 0, 0][..],
        &[0xc0, 255, 255],
        &[0xa0, 0, 2, 1, 1, 0, 0, 1, 1, 0, 0],
    ] {
        assert!(Datagram::decode(bytes).is_err());
    }
}

/// Checks the single data record of `bytes` and returns its borrowed fields.
///
/// # Panics
///
/// Fails unless exactly one record was observed.
fn record(bytes: &[u8]) -> protocol::raknet::Record<'_> {
    let Datagram::Data { records, .. } = checked(bytes, Mtu::Large) else {
        panic!()
    };
    assert_eq!(records.len(), 1);
    records[0]
}

/// Native mode numbers map to distinct delivery layouts, with local-only receipts.
///
/// # Panics
///
/// Fails on a wrong sequencing position, split flag, receipt mapping or retry index.
#[test]
fn delivery() {
    for (bytes, reliable, seq, index, split) in [
        (wire!("sequenced"), false, 1, 0, false),
        (wire!("reliable-sequenced"), true, 0, 1, false),
        (wire!("split-sequenced"), true, 0, 0, true),
    ] {
        let r = record(bytes);
        let Delivery::Sequenced {
            reliable: id,
            sequence,
            order,
        } = r.delivery
        else {
            panic!()
        };
        assert_eq!(
            (
                id.is_some(),
                sequence,
                order.index.0,
                order.channel.0,
                r.fragment.is_some()
            ),
            (reliable, SequenceIndex(seq), index, 2, split)
        );
    }
    assert!(record(wire!("original")) == record(wire!("retry")));
    assert!(matches!(
        record(wire!("receipt-5")).delivery,
        Delivery::Unreliable
    ));
    assert!(matches!(
        record(wire!("receipt-6")).delivery,
        Delivery::Reliable(_)
    ));
    assert!(matches!(
        record(wire!("receipt-7")).delivery,
        Delivery::Ordered { .. }
    ));
}

/// Validates negotiation, rejection identifiers and transport credentials.
///
/// # Panics
///
/// Fails if a known offline response or control is misidentified.
#[test]
fn connection() {
    for (bytes, reason) in [
        (wire!("already"), Refusal::AlreadyConnected),
        (wire!("full"), Refusal::Full),
        (wire!("banned"), Refusal::Banned),
        (wire!("failed"), Refusal::Failed),
        (wire!("incompatible"), Refusal::Incompatible),
    ] {
        assert!(
            checked(bytes, Mtu::Large)
                == Datagram::Refused {
                    reason,
                    server: ServerGuid(*b"server01")
                }
        );
    }
    assert!(checked(wire!("probe-small"), Mtu::Small) == Datagram::Request1);
    assert!(checked(wire!("probe-medium"), Mtu::Medium) == Datagram::Request1);
    assert!(matches!(
        checked(wire!("medium-reply"), Mtu::Medium),
        Datagram::Reply1(_)
    ));
    assert!(matches!(
        checked(wire!("medium-confirm"), Mtu::Medium),
        Datagram::Request2 { .. }
    ));
    assert!(matches!(
        checked(wire!("medium-accepted"), Mtu::Medium),
        Datagram::Reply2 { .. }
    ));
    let password = record(wire!("password"));
    let request = Control::decode(password.body).unwrap();
    assert_eq!(request.encode(), password.body);
    assert!(matches!(request,Control::PasswordRequest{password,..} if password==b"lab"));
    for (bytes, expected) in [
        (wire!("kick"), Control::Disconnect),
        (wire!("invalid-password"), Control::InvalidPassword),
    ] {
        let body = record(bytes).body;
        assert!(Control::decode(body).unwrap() == expected);
        assert_eq!(expected.encode(), body);
        coverage::record(body);
        assert!(Control::decode(&body[..body.len() - 1]).is_err());
        assert!(Control::decode(&[body, &[0]].concat()).is_err());
    }
    let mut invalid = wire!("invalid-password").to_vec();
    invalid[6] = 10;
    assert!(Datagram::decode(&invalid).is_err());
}
