//! Sanitized vehicle, square, command and administrative envelopes from N.

mod coverage;

use protocol::{
    login::Error,
    objects::{Object, Request, Response, Square, VehicleFlags, VehicleId, VehicleRequest},
};

/// Includes a complete object fixture by its literal filename stem.
macro_rules! sample {
    ($name:literal) => {
        include_bytes!(concat!("fixtures/objects-", $name, ".bin")).as_slice()
    };
}

/// Checks the verified client `body` against `expected` and invalid size variants.
///
/// # Errors
///
/// Propagates rejection of the complete sample.
///
/// # Panics
///
/// Fails on incorrect fields or acceptance of a truncated or oversized body.
fn incoming(body: &[u8], expected: Request<'_>) -> Result<(), Error> {
    assert!(Request::decode(body)? == expected);
    for end in 0..body.len() {
        assert!(Request::decode(&body[..end]).is_err());
    }
    let mut extended = body.to_vec();
    extended.push(0);
    assert!(Request::decode(&extended).is_err());
    coverage::record(body);
    Ok(())
}

/// Checks the encoded `response` before recording the server `body`.
///
/// # Errors
///
/// Propagates unexpected encoding failures.
///
/// # Panics
///
/// Fails on any difference from the sanitized server frame.
fn outgoing(response: Response<'_>, body: &[u8]) -> Result<(), Error> {
    assert_eq!(response.encode()?, body);
    coverage::record(body);
    Ok(())
}

/// Vehicle IDs and flags remain distinct in single and double requests.
///
/// # Errors
///
/// Propagates rejection of any supported request or server response.
///
/// # Panics
///
/// Fails on a wrong order, count, mask, removal target or nonempty towing state.
#[test]
fn vehicle_state() -> Result<(), Error> {
    let check = VehicleRequest {
        id: VehicleId(10),
        flags: VehicleFlags::Relevance,
    };
    let full = VehicleRequest {
        flags: VehicleFlags::Full,
        ..check
    };
    let another = VehicleRequest {
        id: VehicleId(11),
        ..check
    };
    for (sample, first, second) in [
        (sample!("vehicle-full"), full, None),
        (sample!("vehicle-check"), check, None),
        (sample!("vehicle-mixed"), full, Some(another)),
        (sample!("vehicle-pair"), check, Some(another)),
    ] {
        incoming(sample, Request::Vehicles { first, second })?;
    }
    outgoing(Response::EmptyTowing, sample!("no-towing"))?;
    outgoing(
        Response::VehicleRemove(VehicleId(10)),
        sample!("vehicle-remove"),
    )
}

/// Windows use an index before XYZ while item removals put it after XYZ.
///
/// # Errors
///
/// Propagates unexpected parsing or encoding failures.
///
/// # Panics
///
/// Fails if the two distinct squares in N558 and N561 are conflated.
#[test]
fn square_events() -> Result<(), Error> {
    let object = Object {
        square: Square { x: 10, y: 12, z: 0 },
        index: 3,
    };
    let glass = Square {
        x: 11,
        ..object.square
    };
    incoming(sample!("window"), Request::SmashWindow(object))?;
    outgoing(Response::SmashWindow(object), sample!("window"))?;
    incoming(sample!("glass"), Request::AddBrokenGlass(glass))?;
    outgoing(Response::AddBrokenGlass(glass), sample!("glass"))?;
    outgoing(Response::RemoveItem(object), sample!("remove-item"))
}

/// Input content is inert and the ticket notification has no world position.
///
/// # Errors
///
/// Propagates unexpected parsing or encoding failures.
///
/// # Panics
///
/// Fails on different count widths, message framing or missing sentinel coordinates.
#[test]
fn command_notice_and_empty_metadata() -> Result<(), Error> {
    incoming(sample!("command"), Request::Command("/........."))?;
    outgoing(Response::AdminNotice(&"n".repeat(44)), sample!("notice"))?;
    outgoing(Response::EmptyMetadata, sample!("metadata"))
}

/// Unsupported masks, null objects and out-of-world references cannot reach gameplay.
///
/// # Panics
///
/// Fails on accepted noncanonical client fields or invalid server object references.
#[test]
fn invalid_references_and_commands() {
    for (source, offset, value) in [
        (sample!("vehicle-mixed"), 3, 255),
        (sample!("vehicle-mixed"), 4, 0),
        (sample!("vehicle-mixed"), 5, 255),
        (sample!("vehicle-mixed"), 8, 2),
        (sample!("vehicle-mixed"), 10, 10),
        (sample!("window"), 3, 0),
        (sample!("window"), 4, 255),
        (sample!("window"), 15, 1),
        (sample!("glass"), 3, 255),
        (sample!("glass"), 11, 32),
        (sample!("command"), 5, b' '),
        (sample!("command"), 6, 0),
        (sample!("command"), 6, 255),
    ] {
        let mut bad = source.to_vec();
        bad[offset] = value;
        assert!(Request::decode(&bad).is_err());
    }
    let mut oversized = sample!("command")[..3].to_vec();
    oversized.extend(2049_i16.to_be_bytes());
    oversized.push(b'/');
    oversized.extend([b'.'; 2048]);
    assert!(Request::decode(&oversized).is_err());
    let square = Square {
        x: 10,
        y: 12,
        z: -1,
    };
    let invalid = Object { square, index: -1 };
    assert!(Response::VehicleRemove(VehicleId(-1)).encode().is_err());
    assert!(
        Response::VehicleRemove(VehicleId(i16::MAX))
            .encode()
            .is_err()
    );
    assert!(Response::SmashWindow(invalid).encode().is_err());
    assert!(Response::RemoveItem(invalid).encode().is_err());
    assert!(
        Response::AddBrokenGlass(Square { x: 65536, ..square })
            .encode()
            .is_err()
    );
    assert!(Response::AdminNotice(&"n".repeat(32768)).encode().is_err());
}
