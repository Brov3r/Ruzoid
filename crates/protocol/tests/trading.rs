//! Primary-player trade request and window closure from the services capture.

mod coverage;

use protocol::{connected::OnlineId, login::Error, social::Request};

/// Request and close address the same online peer in S2002 and S2118.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete client message.
///
/// # Panics
///
/// Fails on an incorrect operation or target, accepted truncation or trailing data.
#[test]
fn primary_trade_controls() -> Result<(), Error> {
    let destination = OnlineId(4);
    for (body, expected) in [
        (
            include_bytes!("fixtures/social-trading-request.bin").as_slice(),
            Request::Trade { destination },
        ),
        (
            include_bytes!("fixtures/social-trading-closed.bin").as_slice(),
            Request::CloseTrade { destination },
        ),
    ] {
        assert!(Request::decode(body, |_| None)? == expected);
        for end in 0..body.len() {
            assert!(Request::decode(&body[..end], |_| None).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(Request::decode(&extra, |_| None).is_err());
        coverage::record(body);
    }
    Ok(())
}

/// The sender is a local slot and the destination is an independent online ID.
///
/// # Errors
///
/// Propagates rejection of a valid boundary destination.
///
/// # Panics
///
/// Fails on a non-primary sender, an unsupported state or an out-of-range peer.
#[test]
fn trade_fields_are_bounded() -> Result<(), Error> {
    let original = *include_bytes!("fixtures/social-trading-closed.bin");
    for (offset, value) in [(3, 1), (4, 1), (5, 255), (5, 4), (7, 1), (7, 255)] {
        let mut bad = original;
        bad[offset] = value;
        assert!(Request::decode(&bad, |_| None).is_err());
    }
    for id in [0_i16, 1023] {
        let mut control = original;
        control[5..7].copy_from_slice(&id.to_be_bytes());
        assert!(
            Request::decode(&control, |_| None)?
                == Request::CloseTrade {
                    destination: OnlineId(id),
                }
        );
    }
    Ok(())
}
