//! Outgoing sequence rollover and send credit.
use super::*;

/// A split crossing zero preserves order, reliable numbers and ACK identity.
///
/// # Panics
///
/// Fails if a counter overflows or an ACK releases an unrelated fragment.
#[test]
fn rollover() {
    let mut sender = Sender {
        sequence: MASK,
        reliable: MASK,
        group: u16::MAX,
        ..Sender::default()
    };
    sender.order.insert(Channel(1), (MASK, 0));
    let packets = sender.reliable(&[0; 1433], Some(Channel(1))).unwrap();
    assert_eq!(packets.len(), 2);
    assert_eq!(sender.sequence, 1);
    assert_eq!(sender.reliable, 1);
    assert_eq!(sender.group, 0);
    assert_eq!(sender.order[&Channel(1)], (0, 0));
    sender
        .feedback(
            &[Ack {
                first: DatagramId(0),
                last: DatagramId(0),
            }],
            false,
        )
        .unwrap();
    assert_eq!(sender.pending.len(), 1);
    assert_eq!(sender.pending[0].reliable, Some(MASK));
}

/// Repeated loss is bounded, halves admission credit and preserves backoff.
///
/// # Panics
///
/// Fails on an unbounded retry, premature expiry or incorrect congestion window.
#[test]
fn retry_budget() {
    let mut sender = Sender::default();
    sender.reliable(&[1], None).unwrap();
    for (attempt, ms) in [1000, 3000, 7000, 11000, 15000, 19000, 23000, 27000]
        .into_iter()
        .enumerate()
    {
        sender.now = Duration::from_millis(ms - 1);
        assert!(sender.retry().unwrap().is_empty());
        sender.now = Duration::from_millis(ms);
        assert_eq!(sender.retry().unwrap().len(), 1);
        assert_eq!(sender.window, if attempt == 0 { 128 } else { 64 });
    }
    sender.now = Duration::from_secs(31);
    assert_eq!(sender.retry(), Err(SessionError::Timeout));
}

/// Verifies update numbers, receipt flags and reliable promotion for the smallest MTU.
///
/// # Panics
///
/// Fails on a negotiated-size violation or a wrong ordering position.
#[test]
fn updates() {
    let mut sender = Sender {
        mtu: Mtu::Small,
        ..Sender::default()
    };
    let channel = Channel(4);
    let mode = Mode::Sequenced {
        channel,
        reliable: false,
    };
    for (bytes, expected_seq, expected_pos) in [(1, 0, 0), (517, 1, 0), (1, 0, 1)] {
        let packets = sender.send(&vec![1; bytes], mode, None).unwrap();
        assert_eq!(packets.len(), bytes.div_ceil(516));
        for packet in packets {
            assert!(packet.len() <= 548);
            let Datagram::Data { records, .. } = Datagram::decode(&packet).unwrap() else {
                panic!()
            };
            let Delivery::Sequenced {
                reliable,
                sequence,
                order,
            } = records[0].delivery
            else {
                panic!()
            };
            assert_eq!(reliable.is_some(), bytes > 516);
            assert_eq!((sequence.0, order.index.0), (expected_seq, expected_pos));
        }
        if bytes > 516 {
            sender.reliable(&[1], Some(channel)).unwrap();
        }
    }
}
