//! Server-side transport scenarios using shared sanitized fixtures and synthetic game bodies.

use net::{Phase, Session, SessionError};
use protocol::raknet::{
    Channel, Control, DataFlag, Datagram, DatagramId, Delivery, Fragment, GroupId, Order,
    OrderIndex, Record, ReliableIndex, ServerGuid,
};
use std::net::{Ipv4Addr, SocketAddrV4};

/// Reads a named sanitized protocol fixture at compile time.
macro_rules! fixture {
    ($name:literal) => {
        include_bytes!(concat!("../../protocol/tests/fixtures/", $name, ".bin"))
    };
}

/// Replacement server time used by the accepted and incoming fixtures.
const NOW: [u8; 8] = *b"srv-time";

/// Constructs a session with the replacement IPv4 endpoints and server identity.
fn fresh() -> Session {
    Session::new(
        ServerGuid(0x0123456789abcdef_u64.to_be_bytes()),
        SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 1), 16261),
        SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 2), 30000),
        [SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0); 10],
    )
}

/// Encodes client `records` under the supplied datagram `sequence`.
///
/// # Panics
///
/// Panics if test data violates wire limits.
fn packet(sequence: u32, records: Vec<Record<'_>>) -> Vec<u8> {
    Datagram::Data {
        flag: DataFlag::Flag84,
        sequence: DatagramId(sequence),
        records,
    }
    .encode()
    .unwrap()
}

/// Wraps `body` at reliable index `id` with no ordering constraints.
fn reliable(id: u32, body: &[u8]) -> Record<'_> {
    Record {
        delivery: Delivery::Reliable(ReliableIndex(id)),
        fragment: None,
        body,
    }
}

/// Places `body` at `index` on `channel` using reliable index `id`.
fn ordered(id: u32, channel: u8, index: u32, body: &[u8]) -> Record<'_> {
    Record {
        delivery: Delivery::Ordered {
            reliable: ReliableIndex(id),
            order: Order {
                channel: Channel(channel),
                index: OrderIndex(index),
            },
        },
        fragment: None,
        body,
    }
}

/// Plays the first two probe pairs through a fresh session.
///
/// # Panics
///
/// Panics if the fixture exchange fails or replies differ from A2 and A4.
fn probed() -> Session {
    let mut session = fresh();
    let first = session.receive(fixture!("request1"), NOW).unwrap();
    assert_eq!(first.replies, [fixture!("reply1-a").to_vec()]);
    let second = session.receive(fixture!("request2"), NOW).unwrap();
    assert_eq!(second.replies, [fixture!("reply2").to_vec()]);
    session
}

/// Accepts the connected request. The client has yet to confirm.
///
/// # Panics
///
/// Panics if the acknowledgement, acceptance or resulting phase differs from A5–7.
fn accepted() -> Session {
    let mut session = probed();
    let out = session.receive(fixture!("request"), NOW).unwrap();
    assert_eq!(
        out.replies,
        [fixture!("ack").to_vec(), fixture!("accepted").to_vec()]
    );
    assert_eq!(session.phase(), Phase::Incoming);
    session
}

/// Confirms acceptance with the sanitized A8 body alone.
///
/// # Panics
///
/// Panics if confirmation fails.
fn connected() -> Session {
    let mut session = accepted();
    let input = packet(1, vec![ordered(1, 0, 0, fixture!("incoming-body"))]);
    session.receive(&input, NOW).unwrap();
    assert_eq!(session.phase(), Phase::Connected);
    session
}

/// A native peer notice cannot enter either direction of a connected transport.
///
/// # Panics
///
/// Fails if a local notice can be sent, a forged control reaches the game,
/// or the invalid control fails to close its sender's session.
#[test]
fn native_notices_are_not_peer_controls() {
    use protocol::raknet::WireError;
    for kind in [0x1f, 0x20, 0x21] {
        let mut session = connected();
        let prefix = [kind, 1];
        let pending = session.pending_count();
        assert!(matches!(
            session.send_with(&prefix, net::Mode::Reliable, None),
            Err(SessionError::Unexpected)
        ));
        assert_eq!(session.pending_count(), pending);
        assert_eq!(session.phase(), Phase::Connected);
        let input = packet(2, vec![reliable(2, &[0x86, 0, 187]), reliable(3, &prefix)]);
        assert!(matches!(
            session.receive(&input, NOW),
            Err(SessionError::Wire(WireError::UnexpectedId))
        ));
        assert_eq!(session.phase(), Phase::Closed);
        assert_eq!(session.pending_count(), 0);
    }
}

/// Reproduces A8's batching with a synthetic game envelope and checks duplicate ACKs.
///
/// # Panics
///
/// Fails on premature delivery, missing ACKs or repeated application messages.
#[test]
fn handshake_and_duplicate_batch() {
    let mut session = accepted();
    assert_eq!(session.pending_count(), 1);
    let repeat = session.receive(fixture!("request"), NOW).unwrap();
    assert_eq!(repeat.replies, [fixture!("ack").to_vec()]);
    let voice = fixture!("voice-request-body");
    let game = [0x86, 0, 1];
    let input = packet(
        1,
        vec![
            ordered(1, 0, 0, fixture!("incoming-body")),
            ordered(2, 0, 1, voice),
            ordered(3, 0, 2, &game),
        ],
    );
    let out = session.receive(&input, NOW).unwrap();
    assert_eq!(session.phase(), Phase::Connected);
    assert_eq!(out.messages, [voice.to_vec(), game.to_vec()]);
    assert_eq!(out.replies, [vec![0xc0, 0, 1, 1, 1, 0, 0]]);
    let repeat = session.receive(&input, NOW).unwrap();
    assert_eq!(repeat.replies, out.replies);
    assert!(repeat.messages.is_empty());
    session.receive(fixture!("ack"), NOW).unwrap();
    assert_eq!(session.pending_count(), 0);
}

/// Closing voice on a voice-disabled server preserves the underlying transport.
///
/// # Panics
///
/// Fails if the authenticated peer loses its session, receives no acknowledgment
/// or delivers a voice control as a game request.
#[test]
fn voice_close_keeps_transport() {
    let mut session = connected();
    let close = packet(2, vec![ordered(2, 0, 1, fixture!("voice-close-body"))]);
    let result = session.receive(&close, NOW).unwrap();
    assert_eq!(session.phase(), Phase::Connected);
    assert!(result.messages.is_empty());
    assert_eq!(result.replies, [vec![0xc0, 0, 1, 1, 2, 0, 0]]);
}

/// Offline ping leaves the handshake untouched and connected ping echoes the token.
///
/// # Panics
///
/// Fails on a wrong token, unexpected counter change or missing ACK.
#[test]
fn latency_probes() {
    let mut session = fresh();
    assert_eq!(
        session.receive(fixture!("ping"), NOW).unwrap().replies,
        [fixture!("pong").to_vec()]
    );
    assert_eq!(session.phase(), Phase::Probe);
    let mut session = connected();
    let out = session.receive(fixture!("connected-ping"), NOW).unwrap();
    assert_eq!(out.replies.len(), 2);
    assert_eq!(out.replies[0], [0xc0, 0, 1, 1, 2, 0, 0]);
    let Datagram::Data {
        sequence, records, ..
    } = Datagram::decode(&out.replies[1]).unwrap()
    else {
        panic!()
    };
    assert_eq!(sequence, DatagramId(1));
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].delivery, Delivery::Unreliable);
    assert_eq!(records[0].body, &fixture!("ping-pong")[19..]);
    assert_eq!(session.pending_count(), 1);
}

/// A wrong endpoint, GUID or echo must invalidate only the affected session.
///
/// # Panics
///
/// Fails if a mismatched field is accepted or buffered state survives rejection.
#[test]
fn rejects_mismatched_handshakes() {
    let mut session = fresh();
    session.receive(fixture!("request1"), NOW).unwrap();
    let mut request = *fixture!("request2");
    request[23] ^= 1;
    assert_eq!(
        session.receive(&request, NOW).err(),
        Some(SessionError::Mismatch)
    );
    let mut request = *fixture!("request");
    request[11] ^= 1;
    assert_eq!(
        probed().receive(&request, NOW).err(),
        Some(SessionError::Mismatch)
    );
    let mut incoming = *fixture!("incoming-body");
    incoming[78] ^= 1;
    let mut session = accepted();
    let input = packet(1, vec![ordered(1, 0, 0, &incoming)]);
    assert_eq!(
        session.receive(&input, NOW).err(),
        Some(SessionError::Mismatch)
    );
    assert_eq!(session.phase(), Phase::Closed);
    assert_eq!(session.pending_count(), 0);
}

/// Application messages require a confirmed transport and stop at disconnect.
///
/// # Panics
///
/// Fails if early, malformed or late input can cross the connection boundary.
#[test]
fn lifecycle() {
    let early = packet(1, vec![reliable(1, &[0x86, 0, 1])]);
    assert_eq!(
        accepted().receive(&early, NOW).err(),
        Some(SessionError::Unexpected)
    );
    assert_eq!(
        fresh().send(&[0x86, 0, 1], None).err(),
        Some(SessionError::Unexpected)
    );
    let mut malformed = connected();
    assert!(matches!(
        malformed.receive(&[0x84], NOW),
        Err(SessionError::Wire(_))
    ));
    assert_eq!(malformed.phase(), Phase::Closed);
    let mut session = connected();
    let end = packet(2, vec![ordered(2, 0, 1, &Control::Disconnect.encode())]);
    assert_eq!(
        session.receive(&end, NOW).unwrap().replies,
        [vec![0xc0, 0, 1, 1, 2, 0, 0]]
    );
    assert_eq!(session.phase(), Phase::Closed);
    assert!(session.receive(fixture!("request1"), NOW).is_err());
}

/// A channel gap cannot stall a different channel or duplicate a reliable body.
///
/// # Panics
///
/// Fails on cross-channel blocking, out-of-order release or duplicate delivery.
#[test]
fn independent_channels_and_reliable_indices() {
    let mut session = connected();
    let later = packet(
        3,
        vec![
            ordered(4, 0, 3, &[134, 0, 3]),
            ordered(3, 0, 2, &[134, 0, 2]),
            ordered(5, 1, 0, &[134, 1, 0]),
        ],
    );
    assert_eq!(
        session.receive(&later, NOW).unwrap().messages,
        [vec![134, 1, 0]]
    );
    let earlier = packet(2, vec![ordered(2, 0, 1, &[134, 0, 1])]);
    assert_eq!(
        session.receive(&earlier, NOW).unwrap().messages,
        [vec![134, 0, 1], vec![134, 0, 2], vec![134, 0, 3]]
    );
    let duplicate = packet(
        4,
        vec![reliable(6, &[134, 1, 1]), reliable(6, &[134, 1, 1])],
    );
    assert_eq!(
        session.receive(&duplicate, NOW).unwrap().messages,
        [vec![134, 1, 1]]
    );
}

/// Constructs one of two ordered fragments at `index` for group `group` with record `id`.
fn part(id: u32, group: u16, index: u32) -> Record<'static> {
    let body: &[u8] = if index == 0 { &[134, 0] } else { &[1, 2] };
    Record {
        fragment: Some(Fragment {
            count: 2,
            group: GroupId(group),
            index,
        }),
        ..ordered(id, 0, 1, body)
    }
}

/// An out-of-order final part cannot advance the channel before assembly.
///
/// # Panics
///
/// Fails on premature, incomplete or incorrectly ordered delivery.
#[test]
fn ordered_reassembly() {
    let mut session = connected();
    let tail = packet(2, vec![part(2, 0, 1), ordered(3, 0, 2, &[134, 0, 2])]);
    assert!(session.receive(&tail, NOW).unwrap().messages.is_empty());
    let head = packet(3, vec![part(2, 0, 1), part(4, 0, 0)]);
    assert_eq!(
        session.receive(&head, NOW).unwrap().messages,
        [vec![134, 0, 1, 2], vec![134, 0, 2]]
    );
}

/// A conflicting count or repeated fragment position under a fresh index is rejected.
///
/// # Panics
///
/// Fails if distinct metadata can be spliced into a single message.
#[test]
fn conflicting_fragments() {
    let mut changed = part(3, 0, 1);
    changed.fragment.as_mut().unwrap().count = 3;
    for second in [changed, part(3, 0, 0)] {
        let input = packet(2, vec![part(2, 0, 0), second]);
        assert_eq!(
            connected().receive(&input, NOW).err(),
            Some(SessionError::Conflict)
        );
    }
}

/// Receive limits apply to active groups, queued bodies and missing sequence numbers.
///
/// # Panics
///
/// Fails if any synthetic over-budget batch can be admitted.
#[test]
fn receive_budgets() {
    let groups = (0..17_u16)
        .map(|id| part(2 + u32::from(id), id, 0))
        .collect();
    let waiting = (2..35).map(|id| ordered(id, 0, id, &[134, 0, 1])).collect();
    for input in [
        packet(2, groups),
        packet(2, waiting),
        packet(2050, vec![reliable(2, &[134, 0, 1])]),
    ] {
        assert_eq!(
            connected().receive(&input, NOW).err(),
            Some(SessionError::Limit)
        );
    }
}

/// Reliable output splits at the local limit and retires only the acknowledged interval.
///
/// # Panics
///
/// Fails if a rejected send consumes counters or the two fragments diverge in order.
#[test]
fn outbound_fragments_and_ack_ranges() {
    let mut session = connected();
    let mut body = vec![134; 1432 * 64 + 1];
    assert_eq!(session.send(&body, None).err(), Some(SessionError::Limit));
    body.truncate(1433);
    let out = session.send(&body, Some(Channel(0))).unwrap();
    assert_eq!(out.len(), 2);
    assert_eq!(session.pending_count(), 3);
    for (index, bytes) in (0..2).zip(&out) {
        let Datagram::Data {
            sequence, records, ..
        } = Datagram::decode(bytes).unwrap()
        else {
            panic!()
        };
        assert_eq!(sequence, DatagramId(index + 1));
        assert_eq!(records.len(), 1);
        assert_eq!(
            records[0].fragment,
            Some(Fragment {
                count: 2,
                group: GroupId(0),
                index
            })
        );
        assert_eq!(
            records[0].delivery,
            ordered(index + 1, 0, 1, &body).delivery
        );
        assert_eq!(records[0].body.len(), if index == 0 { 1432 } else { 1 });
    }
    for _ in 0..2 {
        session.receive(fixture!("ack-range"), NOW).unwrap();
        assert_eq!(session.pending_count(), 1);
    }
    session.receive(fixture!("ack"), NOW).unwrap();
    assert_eq!(session.pending_count(), 0);
    let future = [0xc0, 0, 1, 0, 0, 0, 0, 255, 255, 255];
    assert_eq!(
        session.receive(&future, NOW).err(),
        Some(SessionError::Unsent)
    );
}
use net::{Mode, Receipt, ReceiptId};
use protocol::raknet::{Mtu, SequenceIndex};
use std::time::Duration;

/// Converts test milliseconds `ms` to session time.
fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// NACK and timeout both preserve record identity. Late ACKs retire all copies.
///
/// # Panics
///
/// Fails on duplicate retransmission, wrong RTT or incomplete cleanup.
#[test]
fn loss_recovery() {
    let mut s = connected();
    s.receive_at(fixture!("ack"), at(50)).unwrap();
    assert_eq!(s.rtt(), Some(at(50)));
    assert_eq!(s.rto(), at(150));
    let id = ReceiptId(5);
    let first = s
        .send_with(&[134; 1433], Mode::Ordered(Channel(2)), Some(id))
        .unwrap();
    let resend = s.receive_at(fixture!("nack"), at(51)).unwrap().replies;
    assert_eq!(resend.len(), 1);
    assert_eq!(&resend[0][4..], &first[1][4..]);
    assert_eq!(resend[0][1], 3);
    assert!(
        s.receive_at(fixture!("nack"), at(52))
            .unwrap()
            .replies
            .is_empty()
    );
    assert!(s.poll(at(199)).unwrap().is_empty());
    assert_eq!(s.poll(at(200)).unwrap()[0][1], 4);
    s.receive_at(&[0xc0, 0, 1, 1, 4, 0, 0], at(201)).unwrap();
    assert!(s.take_receipts().is_empty());
    s.receive_at(fixture!("ack-range"), at(202)).unwrap();
    assert_eq!(s.pending_count(), 0);
    assert_eq!(s.rtt(), Some(at(50)));
    assert_eq!(
        s.take_receipts(),
        [Receipt {
            id,
            delivered: true
        }]
    );
    assert!(s.poll(at(900)).unwrap().is_empty());
}

/// Monitored unreliable traffic reports loss without retransmitting.
///
/// # Panics
///
/// Fails if retries, keepalive, ACKs or idle cleanup diverge from policy.
#[test]
fn timeouts() {
    let mut s = connected();
    s.receive_at(fixture!("ack"), at(10)).unwrap();
    let id = ReceiptId(7);
    s.send_with(&[134, 0, 1], Mode::Unreliable, Some(id))
        .unwrap();
    assert!(s.poll(at(110)).unwrap().is_empty());
    assert_eq!(
        s.take_receipts(),
        [Receipt {
            id,
            delivered: false
        }]
    );
    let ping = s.poll(at(5000)).unwrap();
    assert_eq!(ping.len(), 1);
    assert_eq!(&ping[0][7..], Control::Ping(5000u64.to_be_bytes()).encode());
    assert_eq!(s.poll(at(30000)), Err(SessionError::Timeout));
    assert_eq!(s.phase(), Phase::Closed);
    assert_eq!(probed().poll(at(10000)), Err(SessionError::Timeout));
    let mut s = connected();
    s.receive_at(&packet(2, vec![part(2, 1, 0)]), at(10))
        .unwrap();
    assert_eq!(s.poll(at(10010)), Err(SessionError::Timeout));
}

/// Unreliable holes cannot stall later traffic. Updates never regress within a position.
///
/// # Panics
///
/// Fails if a gap, duplicate or reordered update causes stale delivery.
#[test]
fn sequenced_and_gaps() {
    let mut s = connected();
    let update = |index, sequence, body| Record {
        delivery: Delivery::Sequenced {
            reliable: None,
            sequence: SequenceIndex(sequence),
            order: Order {
                channel: Channel(3),
                index: OrderIndex(index),
            },
        },
        fragment: None,
        body,
    };
    let out = s
        .receive(&packet(3, vec![update(0, 1, &[134, 0, 1])]), NOW)
        .unwrap();
    assert_eq!(out.replies[1], fixture!("nack"));
    assert_eq!(out.messages, [vec![134, 0, 1]]);
    assert!(
        s.receive(&packet(2, vec![update(0, 0, &[134, 0, 2])]), NOW)
            .unwrap()
            .messages
            .is_empty()
    );
    let future = packet(
        4,
        vec![update(1, 0, &[134, 0, 3]), update(1, 1, &[134, 0, 4])],
    );
    assert!(s.receive(&future, NOW).unwrap().messages.is_empty());
    let out = s
        .receive(&packet(5, vec![ordered(2, 3, 0, &[134, 0, 5])]), NOW)
        .unwrap();
    assert_eq!(out.messages, [vec![134, 0, 5], vec![134, 0, 4]]);
}

/// A protected connection rejects the wrong password and accepts a matching one.
///
/// # Panics
///
/// Fails on a negotiation mismatch, missing rejection or lost final ACK.
#[test]
fn protected_handshake_and_kick() {
    for secret in [b"bad", b"lab"] {
        let mut s = fresh().after_probe(Mtu::Medium, secret);
        s.receive(fixture!("medium-confirm"), NOW).unwrap();
        let reply = s.receive(fixture!("password"), NOW).unwrap();
        if secret == b"bad" {
            assert_eq!(reply.replies[1], fixture!("invalid-password"));
            assert_eq!(s.phase(), Phase::Closing);
            s.receive(fixture!("ack"), NOW).unwrap();
            assert_eq!(s.phase(), Phase::Closed);
        } else {
            assert_eq!(s.phase(), Phase::Incoming);
        }
    }
    let mut s = connected();
    s.receive(fixture!("ack"), NOW).unwrap();
    let kick = s.kick().unwrap();
    assert_eq!(&kick[0][4..], &fixture!("kick")[4..]);
    assert_eq!(s.phase(), Phase::Closing);
    assert_eq!(s.poll(at(1000)).unwrap().len(), 1);
    s.poll(at(2000)).unwrap();
    assert_eq!(s.phase(), Phase::Closed);
}
