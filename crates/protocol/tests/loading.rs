//! Capture-based checks for Build 42 game loading on a fresh world.
mod coverage;

use protocol::{
    loading::{Resource, Resources, Service},
    login::{Error, PART_SIZE},
};

/// Returns ordered synthetic UUIDs without including the game's catalog.
fn media() -> Vec<String> {
    (0..352)
        .map(|id| format!("00000000-0000-0000-0000-{id:012x}"))
        .collect()
}

/// Checks the four sequential requests and the later standalone map request.
///
/// # Panics
///
/// Fails on an incorrect sequence, accepted incomplete body or unknown ID.
#[test]
fn requests() {
    let mut next = Some(Resource::Outfits);
    for (expected, body) in [
        (
            Resource::Outfits,
            include_bytes!("fixtures/outfits-request.bin"),
        ),
        (
            Resource::PlayerZombies,
            include_bytes!("fixtures/loading-zombies-request.bin"),
        ),
        (
            Resource::Radio,
            include_bytes!("fixtures/loading-radio-request.bin"),
        ),
        (
            Resource::Map,
            include_bytes!("fixtures/loading-map-request.bin"),
        ),
        (
            Resource::Visited,
            include_bytes!("fixtures/loading-visited-request.bin"),
        ),
    ] {
        if expected == Resource::Visited {
            assert!(next.is_none());
        } else {
            assert_eq!(next, Some(expected));
        }
        let request = Resource::decode(body).unwrap();
        assert_eq!(request, expected);
        next = request.next();
        for end in 0..body.len() {
            assert!(Resource::decode(&body[..end]).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(Resource::decode(&extra).is_err());
    }
    assert!(next.is_none());
    for id in [0, 6, 255] {
        assert!(Resource::decode(&[0x86, 0, 0x2b, 1, id]).is_err());
    }
    assert!(Resource::decode(&[0x86, 0, 0x2b, 2, 1]).is_err());
}

/// Reassembles `packets`, checking the byte count, total and offset of every part.
///
/// # Panics
///
/// Fails on a missing header, discontinuous offset or inconsistent length.
fn reassemble(packets: &[Vec<u8>]) -> Vec<u8> {
    let mut result = Vec::new();
    let total = i32::from_be_bytes(packets[0][5..9].try_into().unwrap());
    for packet in packets {
        assert_eq!(&packet[..9], &packets[0][..9]);
        assert_eq!(
            &packet[9..13],
            i32::try_from(result.len()).unwrap().to_be_bytes()
        );
        let size = PART_SIZE.min(usize::try_from(total).unwrap() - result.len());
        assert_eq!(packet.len(), 17 + size);
        assert_eq!(&packet[13..17], i32::try_from(size).unwrap().to_be_bytes());
        result.extend_from_slice(&packet[17..]);
    }
    assert_eq!(result.len(), usize::try_from(total).unwrap());
    result
}

/// Both joins use four outfit parts and fourteen recorded media parts.
///
/// # Errors
///
/// Propagates synthetic resource generation failures.
///
/// # Panics
///
/// Fails on a mismatched reference header, seed range, count or index order.
#[test]
fn multipart() -> Result<(), Error> {
    let ids = media();
    let resources = Resources::new(95, &ids)?;
    let outfits = resources.replies(Resource::Outfits);
    assert_eq!(outfits.len(), 4);
    assert!(outfits[0].starts_with(include_bytes!("fixtures/loading-outfits-first.bin")));
    assert!(outfits[3].starts_with(include_bytes!("fixtures/loading-outfits-tail.bin")));
    let payload = reassemble(outfits);
    assert_eq!(payload.len(), 4010);
    for seed in payload[10..].as_chunks::<8>().0 {
        assert!((0..2147483647).contains(&i64::from_be_bytes(*seed)));
    }
    assert_eq!(
        outfits,
        Resources::new(95, &ids)?.replies(Resource::Outfits)
    );
    assert_ne!(
        outfits,
        Resources::new(96, &ids)?.replies(Resource::Outfits)
    );
    let radio = resources.replies(Resource::Radio);
    assert_eq!(radio.len(), 14);
    assert!(radio[0].starts_with(include_bytes!("fixtures/loading-radio-first.bin")));
    assert!(radio[13].starts_with(include_bytes!("fixtures/loading-radio-tail.bin")));
    let payload = reassemble(radio);
    assert_eq!(payload.len(), 13380);
    for (field, id) in payload[4..].as_chunks::<38>().0.iter().zip(ids) {
        assert_eq!(&field[..2], [0, 36]);
        assert_eq!(&field[2..], id.as_bytes());
    }
    Ok(())
}

/// Empty data uses FullData with no embedded length header.
///
/// # Errors
///
/// Propagates synthetic resource generation failures.
///
/// # Panics
///
/// Fails on a mismatched descriptor, symbol or exploration response.
#[test]
fn empty_full_messages() -> Result<(), Error> {
    let resources = Resources::new(0, &media())?;
    for (query, expected) in [
        (
            Resource::PlayerZombies,
            include_bytes!("fixtures/loading-zombies-empty.bin").as_slice(),
        ),
        (
            Resource::Map,
            include_bytes!("fixtures/loading-map-empty.bin").as_slice(),
        ),
        (
            Resource::Visited,
            &[0x86, 0, 0x2b, 2, 5, 0, 0, 0, 0, 0, 0, 0, 0],
        ),
    ] {
        let replies = resources.replies(query);
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0], expected);
    }
    Ok(())
}

/// A world without recordings sends FullData with one signed zero count.
///
/// # Errors
///
/// Propagates empty resource construction or request decoding failures.
///
/// # Panics
///
/// Fails if an empty list stalls the request sequence or changes the framing.
#[test]
fn no_recordings() -> Result<(), Error> {
    let resources = Resources::new(27, &[])?;
    let resource = Resource::decode(include_bytes!("fixtures/loading-radio-request.bin"))?;
    let packets = resources.replies(resource);
    assert_eq!(packets.len(), 1);
    assert_eq!(packets[0], [0x86, 0, 0x2b, 2, 3, 0, 0, 0, 0]);
    assert_eq!(resource.next(), Some(Resource::Map));
    Ok(())
}

/// Populated lists must preserve the order expected by the stock client.
///
/// # Panics
///
/// Fails on an accepted incomplete, excessive, duplicate, reordered or invalid ID list.
#[test]
fn malformed_media() {
    let mut ids = media();
    assert!(matches!(Resources::new(0, &ids[1..]), Err(Error::Length)));
    ids.push(String::new());
    assert!(matches!(Resources::new(0, &ids), Err(Error::Length)));
    ids.pop();
    ids.swap(3, 4);
    assert!(matches!(Resources::new(0, &ids), Err(Error::Field)));
    ids[3] = ids[4].clone();
    assert!(matches!(Resources::new(0, &ids), Err(Error::Field)));
    let mut ids = media();
    ids[3].replace_range(8..9, "_");
    assert!(matches!(Resources::new(0, &ids), Err(Error::Field)));
}

/// A365 and A369 are empty requests for independent game services.
///
/// # Errors
///
/// Propagates service request parsing and encoding failures.
///
/// # Panics
///
/// Fails on malformed input acceptance, a changed station record or wrong seed layout.
#[test]
fn services() -> Result<(), Error> {
    for (kind, body) in [
        (
            Service::Radio,
            include_bytes!("fixtures/loading-station-request.bin"),
        ),
        (
            Service::Fishing,
            include_bytes!("fixtures/loading-fishing-request.bin"),
        ),
    ] {
        assert_eq!(Service::decode(body)?, kind);
        coverage::record(body);
        for end in 0..body.len() {
            assert!(Service::decode(&body[..end]).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(Service::decode(&extra).is_err());
    }
    let radio = Service::Radio.reply(96400, 0)?;
    assert_eq!(&radio[..7], [0x86, 1, 0x26, 0, 0, 0, 1]);
    assert_eq!(
        &radio[7..64],
        include_bytes!("fixtures/loading-station-emergency.bin")
    );
    assert_eq!(&radio[64..], [0]);
    assert_eq!(Service::Radio.reply(97001, 0), Err(Error::Field));
    let fishing = Service::Fishing.reply(96400, 19433)?;
    let reference = include_bytes!("fixtures/loading-fishing-empty.bin");
    assert_eq!(&fishing[..7], &reference[..7]);
    assert_eq!(&fishing[11..], &reference[11..]);
    assert!((0..100000).contains(&i32::from_be_bytes(fishing[7..11].try_into().unwrap())));
    assert_eq!(Service::Fishing.reply(96400, -1), Err(Error::Field));
    Ok(())
}
