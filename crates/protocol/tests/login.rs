//! Sanitized game exchange through the first profile lookup.
mod coverage;

use protocol::login::{
    ClientMessage, DETAILS_SIZE, Error, PART_SIZE, PlayerSlot, RegionId, Response,
};

/// A8 with a synthetic name and credential in the original byte ranges.
const LOGIN: &[u8; 86] = include_bytes!("fixtures/login.bin");
/// First server part at offset zero in A73.
const FIRST: &[u8; 1041] = include_bytes!("fixtures/details-first.bin");
/// Final server part in the last record of A204.
const LAST: &[u8; 290] = include_bytes!("fixtures/details-last.bin");
/// First reassembled region with an inert table of the captured length.
const REGION: &[u8; 16778] = include_bytes!("fixtures/region.bin");

/// Compares `body` against `expected` and checks every incomplete prefix and one extra byte.
///
/// # Panics
///
/// Fails on misclassification or acceptance of an invalid boundary.
fn client(body: &[u8], expected: ClientMessage) {
    assert_eq!(ClientMessage::decode(body), Ok(expected));
    coverage::record(body);
    for n in 0..body.len() {
        assert!(ClientMessage::decode(&body[..n]).is_err());
    }
    let mut longer = body.to_vec();
    longer.push(0);
    assert!(ClientMessage::decode(&longer).is_err());
}

/// A8/B11, A206/B208 and the profile queries distinguish direction and slot.
///
/// # Panics
///
/// Fails if a captured event is lost or a server part is accepted as client input.
#[test]
fn observed_client_messages() {
    client(LOGIN, ClientMessage::Login);
    client(
        include_bytes!("fixtures/details-client.bin"),
        ClientMessage::DetailsSignal,
    );
    client(
        include_bytes!("fixtures/profile-zero.bin"),
        ClientMessage::LoadPlayerProfile(PlayerSlot(0)),
    );
    client(
        include_bytes!("fixtures/profile-one.bin"),
        ClientMessage::LoadPlayerProfile(PlayerSlot(1)),
    );
    assert!(ClientMessage::decode(FIRST).is_err());
    assert_eq!(ClientMessage::decode(&[134, 0, 4, 2]), Err(Error::Index));
}

/// Signed counts measure UTF-8 bytes and unsupported fields fail closed.
///
/// # Panics
///
/// Fails if parsing assumes a fixed username width or accepts malformed Login data.
#[test]
fn login_lengths_and_profile_checks() {
    let mut varied = LOGIN[..3].to_vec();
    varied.extend_from_slice(&[0, 4]);
    varied.extend_from_slice("ЯЯ".as_bytes());
    varied.extend_from_slice(&LOGIN[11..]);
    assert_eq!(ClientMessage::decode(&varied), Ok(ClientMessage::Login));
    for (offset, value, expected) in [
        (3, 128, Error::Length),
        (11, 127, Error::Length),
        (73, 255, Error::Length),
        (5, 255, Error::Field),
        (13, 255, Error::Field),
        (75, b'5', Error::Version),
        (85, 0, Error::AuthType),
    ] {
        let mut bad = *LOGIN;
        bad[offset] = value;
        assert_eq!(ClientMessage::decode(&bad), Err(expected));
    }
    let mut blank = *LOGIN;
    blank[5..11].fill(b' ');
    assert_eq!(ClientMessage::decode(&blank), Err(Error::Field));
    let mut short = *LOGIN;
    short[13] = b' ';
    assert_eq!(ClientMessage::decode(&short), Err(Error::Field));
}

/// Compares decoded `body` with `expected` and checks exact wire boundaries.
///
/// # Panics
///
/// Fails if any field, encoded byte or accepted length differs from the fixture.
fn server(body: &[u8], expected: Response<'_>) {
    assert!(Response::decode(body).unwrap() == expected);
    assert_eq!(expected.encode().unwrap(), body);
    coverage::record(body);
    for n in 0..body.len() {
        assert!(Response::decode(&body[..n]).is_err());
    }
    let mut longer = body.to_vec();
    longer.push(0);
    assert!(Response::decode(&longer).is_err());
}

/// A21–33, A73 and A204 exercise the table and both part sizes.
///
/// # Panics
///
/// Fails if a table index, part offset or declared length differs from the capture.
#[test]
fn observed_world_response() {
    server(
        REGION,
        Response::Region {
            id: RegionId(1),
            table: &[0; 16771],
        },
    );
    server(
        FIRST,
        Response::Details {
            offset: 0,
            bytes: &[0; 1024],
        },
    );
    server(
        LAST,
        Response::Details {
            offset: 133120,
            bytes: &[0; 273],
        },
    );
}

/// Invalid table positions, totals, offsets and lengths fail before slicing.
///
/// # Panics
///
/// Fails if an invalid boundary is accepted or arithmetic wraps.
#[test]
fn malformed_world_response() {
    for index in [0, 2, 5, u32::MAX] {
        let mut bad = *REGION;
        bad[3..7].copy_from_slice(&index.to_be_bytes());
        assert!(matches!(Response::decode(&bad), Err(Error::Index)));
        assert_eq!(
            Response::Region {
                id: RegionId(index),
                table: &REGION[7..]
            }
            .encode(),
            Err(Error::Index)
        );
    }
    for start in [5, 9, 13] {
        let mut bad = *FIRST;
        bad[start..start + 4].fill(255);
        assert!(matches!(Response::decode(&bad), Err(Error::Part)));
    }
    for offset in [1, DETAILS_SIZE, usize::MAX, 130 * PART_SIZE] {
        assert_eq!(
            Response::Details {
                offset,
                bytes: &[0; 1024]
            }
            .encode(),
            Err(Error::Part)
        );
    }
}

/// Distinguishes structural Login parsing from account policy checks.
///
/// # Panics
///
/// Fails on mismatched borrowed fields, truncated input or trailing bytes.
#[test]
fn login_fields() {
    use protocol::login::Login;
    let input = Login::decode(LOGIN).unwrap();
    assert_eq!(input.username, "Tester");
    assert_eq!(input.credential.as_bytes(), &LOGIN[13..73]);
    assert_eq!((input.version, input.method), ("42.23.0", 1));
    for n in 0..LOGIN.len() {
        assert!(Login::decode(&LOGIN[..n]).is_err());
    }
    assert!(Login::decode(&[LOGIN.as_slice(), &[0]].concat()).is_err());
    let mut other = *LOGIN;
    other[85] = 3;
    assert_eq!(Login::decode(&other).unwrap().method, 3);
}

/// Checks the four independent reference refusals and hostile localization fields.
///
/// # Panics
///
/// Fails if an encoded reason differs from the official response or accepts invalid framing.
#[test]
fn denials() {
    use protocol::login::AccessDenied as Reason;
    for (bytes, expected) in [
        (
            include_bytes!("fixtures/denied-version.bin").as_slice(),
            Reason::Version("42.20.0".into()),
        ),
        (
            include_bytes!("fixtures/denied-name.bin").as_slice(),
            Reason::InvalidUsername,
        ),
        (
            include_bytes!("fixtures/denied-empty.bin").as_slice(),
            Reason::UserPasswordRequired,
        ),
        (
            include_bytes!("fixtures/denied-password.bin").as_slice(),
            Reason::InvalidUsernamePassword,
        ),
    ] {
        assert_eq!(Reason::decode(bytes).unwrap(), expected);
        assert_eq!(expected.encode().unwrap(), bytes);
        coverage::record(bytes);
        for n in 0..bytes.len() {
            assert!(Reason::decode(&bytes[..n]).is_err());
        }
        assert!(Reason::decode(&[bytes, &[0]].concat()).is_err());
    }
    assert!(Reason::Version("1##2".into()).encode().is_err());
    assert!(Reason::BannedReason("x".repeat(257)).encode().is_err());
    assert!(Reason::decode(&[134, 0, 102, 255, 255]).is_err());
    assert!(Reason::decode(&[134, 0, 102, 0, 1, 255]).is_err());
}
