//! Initial corpse contents requested in N30288 and delivered in N30289.

mod coverage;

use protocol::{
    equipment::{Container, Packet, Source},
    objects::requested_container,
};

/// The first inventory disclosure uses the exact static moving object from the request.
///
/// # Errors
///
/// Propagates decoding errors for either direction.
///
/// # Panics
///
/// Fails if the target or group count differs from the sanitized pair.
#[test]
fn corpse_disclosure() -> Result<(), Box<dyn std::error::Error>> {
    let request = include_bytes!("fixtures/equipment/request-body.bin");
    let reply = include_bytes!("fixtures/equipment/add-body.bin");
    let container = requested_container(request)?;
    assert_eq!(
        container,
        Container::Body {
            square: [1200, 3400, 0],
            index: 1,
        }
    );
    assert!(matches!(
        Packet::decode(reply, Source::Server)?,
        Packet::Add { target, groups } if target == container && groups.len() == 7
    ));
    coverage::record(request);
    coverage::record(reply);
    Ok(())
}

/// Only one complete primary-slot reference to a supported corpse is accepted.
///
/// # Panics
///
/// Fails if the decoder accepts malformed framing, slot, kind, square or index.
#[test]
fn invalid_container_references() {
    let request = include_bytes!("fixtures/equipment/request-body.bin");
    for end in 0..request.len() {
        assert!(requested_container(&request[..end]).is_err());
    }
    assert!(requested_container(&[request.as_slice(), &[0]].concat()).is_err());
    for offset in [0, 2, 3, 4, 5, 6, 10, 14, 15] {
        let mut malformed = *request;
        malformed[offset] = 128;
        assert!(requested_container(&malformed).is_err());
    }
}
