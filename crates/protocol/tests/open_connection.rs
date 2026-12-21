//! Public offline codec tests against sanitized UDP payloads from both joins.

use protocol::raknet::{DecodeError, OpenConnectionReply1, OpenConnectionRequest1, ServerGuid};

/// Identical client payload from A1 and B3 without the UDP header.
const REQUEST: &[u8; 1464] = include_bytes!("fixtures/request1.bin");

/// Server payload from A2 with a synthetic GUID in wire order.
const REPLY_A: &[u8; 28] = include_bytes!("fixtures/reply1-a.bin");

/// Server payload from B4 with a different synthetic GUID ending in zero.
const REPLY_B: &[u8; 28] = include_bytes!("fixtures/reply1-b.bin");

/// Checks both directions against the same captured client probe.
///
/// # Panics
///
/// Fails if the probe is rejected or any encoded byte differs from the capture.
#[test]
fn matches_both_captured_probes() {
    assert_eq!(
        OpenConnectionRequest1::decode(REQUEST),
        Ok(OpenConnectionRequest1)
    );
    assert_eq!(&OpenConnectionRequest1.encode(), REQUEST);
}

/// Compares two independent expected GUIDs and the full captured reply layouts.
///
/// # Panics
///
/// Fails if either direction changes a GUID byte, header, flag or MTU.
#[test]
fn preserves_wire_order_in_both_server_replies() {
    for (payload, guid) in [
        (REPLY_A, [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef]),
        (REPLY_B, [0xfe, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x00]),
    ] {
        let expected = OpenConnectionReply1 {
            server_guid: ServerGuid(guid),
        };
        assert_eq!(OpenConnectionReply1::decode(payload), Ok(expected));
        assert_eq!(&expected.encode(), payload);
    }
}

/// Exercises the common framing contract of `decode` with one valid `payload`.
///
/// The decoded message type `T` is irrelevant to framing errors.
///
/// # Panics
///
/// Fails if any strict prefix, trailing byte, oversized input, wrong ID or
/// damaged marker is accepted or misclassified.
fn check_framing<T>(payload: &[u8], decode: fn(&[u8]) -> Result<T, DecodeError>) {
    let expected = payload.len();
    for actual in 0..expected {
        assert_eq!(
            decode(&payload[..actual]).err(),
            Some(DecodeError::InvalidLength { expected, actual })
        );
    }
    let mut extended = payload.to_vec();
    for actual in [expected + 1, 65_535] {
        extended.resize(actual, 0);
        assert_eq!(
            decode(&extended).err(),
            Some(DecodeError::InvalidLength { expected, actual })
        );
    }
    let mut corrupt = payload.to_vec();
    corrupt[0] ^= 1;
    assert_eq!(decode(&corrupt).err(), Some(DecodeError::UnexpectedId));
    corrupt[0] = payload[0];
    for offset in 1..=16 {
        corrupt[offset] ^= 1;
        assert_eq!(decode(&corrupt).err(), Some(DecodeError::InvalidMagic));
        corrupt[offset] = payload[offset];
    }
}

/// Checks size and offline header validation for both message types.
///
/// # Panics
///
/// Fails if either decoder violates the framing contract in [`check_framing`].
#[test]
fn rejects_malformed_offline_datagrams() {
    check_framing(REQUEST, OpenConnectionRequest1::decode);
    check_framing(REPLY_A, OpenConnectionReply1::decode);
}

/// Checks that a probe must use the captured protocol version and zero padding.
///
/// # Panics
///
/// Fails if the version or any region of the padding escapes validation.
#[test]
fn rejects_unsupported_probe_profiles() {
    let mut probe = *REQUEST;
    probe[17] = 7;
    assert_eq!(
        OpenConnectionRequest1::decode(&probe),
        Err(DecodeError::UnsupportedProtocol)
    );
    probe[17] = REQUEST[17];
    for offset in 18..probe.len() {
        probe[offset] = 1;
        assert_eq!(
            OpenConnectionRequest1::decode(&probe),
            Err(DecodeError::NonZeroPadding)
        );
        probe[offset] = 0;
    }
}

/// Checks security flag and both big-endian MTU bytes independently.
///
/// # Panics
///
/// Fails if a modified reply is accepted or the wrong field is reported.
#[test]
fn rejects_unsupported_reply_profiles() {
    for (offset, error) in [
        (25, DecodeError::UnsupportedSecurity),
        (26, DecodeError::UnsupportedMtu),
        (27, DecodeError::UnsupportedMtu),
    ] {
        let mut reply = *REPLY_B;
        reply[offset] ^= 1;
        assert_eq!(OpenConnectionReply1::decode(&reply), Err(error));
    }
}
