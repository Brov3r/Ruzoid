//! Both profile paths and immediate admission against sanitized game envelopes.
mod coverage;

use protocol::{
    login::{ClientMessage, Error, PlayerSlot},
    profile::Reply,
};

/// B238–240 with substitute coordinates, name and character bytes.
const PRESENT: &[u8; 4028] = include_bytes!("fixtures/present-zero.bin");

/// Checks `body` against `expected` and rejects shorter and longer envelopes.
///
/// # Panics
///
/// Fails on any changed wire byte, wrong field or admitted length error.
fn response(body: &[u8], expected: Reply<'_>) {
    assert!(Reply::decode(body).unwrap() == expected);
    assert_eq!(expected.encode().unwrap(), body);
    coverage::record(body);
    for end in 0..body.len() {
        assert!(Reply::decode(&body[..end]).is_err());
    }
    let mut longer = body.to_vec();
    longer.push(0);
    assert!(Reply::decode(&longer).is_err());
}

/// A306 ends enumeration immediately. B238–240 precede the terminal B244.
///
/// # Panics
///
/// Fails if the two presence forms, slot indices or queue code differ from the traces.
#[test]
fn server_replies() {
    response(
        include_bytes!("fixtures/absent-zero.bin"),
        Reply::Absent(PlayerSlot(0)),
    );
    response(
        PRESENT,
        Reply::Present {
            position: [1.25, 2.5, 0.0],
            name: "Tester",
            character: &[0; 3994],
        },
    );
    response(
        include_bytes!("fixtures/absent-one.bin"),
        Reply::Absent(PlayerSlot(1)),
    );
    response(include_bytes!("fixtures/immediate.bin"), Reply::Immediate);
}

/// Both clients make the same empty queue request followed by resource number one.
///
/// # Panics
///
/// Fails on an incorrect direction, partial request or unexpected trailing byte.
#[test]
fn client_requests() {
    for (body, expected) in [
        (
            include_bytes!("fixtures/queue.bin").as_slice(),
            ClientMessage::LoginQueueRequest,
        ),
        (
            include_bytes!("fixtures/outfits-request.bin").as_slice(),
            ClientMessage::OutfitRequest,
        ),
    ] {
        assert_eq!(ClientMessage::decode(body), Ok(expected));
        assert!(Reply::decode(body).is_err());
        for end in 0..body.len() {
            assert!(ClientMessage::decode(&body[..end]).is_err());
        }
        let mut longer = body.to_vec();
        longer.push(0);
        assert!(ClientMessage::decode(&longer).is_err());
    }
    assert!(ClientMessage::decode(include_bytes!("fixtures/immediate.bin")).is_err());
    assert!(Reply::decode(&[134, 0, 2, 2]).is_err());
}

/// Reject unsupported slots, invalid booleans, coordinates and private data lengths.
///
/// # Panics
///
/// Fails if malformed fields normalize to an accepted profile.
#[test]
fn invalid_saved_character() {
    for (offset, value) in [
        (3, 2),
        (4, 1),
        (20, 0),
        (21, 1),
        (22, 255),
        (23, 255),
        (24, 255),
        (30, 255),
        (33, 0),
    ] {
        let mut body = *PRESENT;
        body[offset] = value;
        assert!(Reply::decode(&body).is_err());
    }
    let mut body = *PRESENT;
    body[5..9].copy_from_slice(&f32::NAN.to_be_bytes());
    assert!(matches!(Reply::decode(&body), Err(Error::Field)));
    assert_eq!(Reply::Absent(PlayerSlot(2)).encode(), Err(Error::Index));
    assert_eq!(
        Reply::Present {
            position: [0.0; 3],
            name: "Tester",
            character: &[]
        }
        .encode(),
        Err(Error::Length)
    );
    assert_eq!(
        Reply::Present {
            position: [0.0; 3],
            name: &"x".repeat(32768),
            character: &[0; 3994]
        }
        .encode(),
        Err(Error::Field)
    );
}
