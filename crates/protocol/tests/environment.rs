//! Captured map, chunk, puddle, teleport and sound packets from the two-player runs.
mod coverage;

use protocol::{
    connected::OnlineId,
    cooperative::ZombieId,
    environment::{
        ChunkObjectStateRequest, Error, MapMarker, MapRequest, MarkerDetails, PlayWorldSound,
        ServerMap, SoundSource, SyncPuddles, Teleport, WorldSoundPacket,
    },
};

/// Borrows a complete sanitized envelope for a specific run and frame.
macro_rules! sample {
    ($name:literal) => {
        include_bytes!(concat!("fixtures/environment/", $name, ".bin")).as_slice()
    };
}

/// Checks that `invalid` rejects every strict prefix of `body`, extra bytes,
/// an incorrect marker and each single-byte mutation in `edits`.
///
/// # Panics
///
/// Fails on an out-of-range edit or an accepted malformed packet.
fn reject(body: &[u8], invalid: impl Fn(&[u8]) -> bool, edits: &[(usize, u8)]) {
    for end in 0..body.len() {
        assert!(invalid(&body[..end]), "accepted prefix of {end} bytes");
    }
    let mut extra = body.to_vec();
    extra.push(0);
    assert!(invalid(&extra));
    for &(offset, value) in edits.iter().chain(&[(0, 0)]) {
        let mut bad = body.to_vec();
        bad[offset] = value;
        assert!(invalid(&bad), "accepted mutation at {offset}");
    }
}

/// Verifies short counts for the full initial grid and smaller movement requests.
///
/// # Errors
///
/// Propagates any unexpected failure decoding or rebuilding a capture.
///
/// # Panics
///
/// Fails on swapped coordinates, incorrect pair counts or missing bounds checks.
#[test]
fn chunk_object_state() -> Result<(), Error> {
    for (body, pairs) in [
        (sample!("216-n4128"), 169_i16),
        (sample!("216-n5915"), 2),
        (sample!("216-n6188"), 1),
    ] {
        let expected = ChunkObjectStateRequest {
            chunks: (0..pairs).map(|i| [150 + i % 13, 425 + i / 13]).collect(),
        };
        assert_eq!(ChunkObjectStateRequest::decode(body)?, expected);
        assert_eq!(expected.encode()?, body);
        coverage::record(body);
        reject(
            body,
            |bytes| ChunkObjectStateRequest::decode(bytes).is_err(),
            &[(3, 255), (6, 3), (7, 32), (9, 255)],
        );
    }
    for count in [-1_i32, 0, 1, 3, 340, i32::MAX] {
        let mut body = vec![0x86, 0, 216];
        body.extend(count.to_be_bytes());
        if (0..=340).contains(&count) {
            body.resize(7 + 2 * usize::try_from(count).unwrap(), 0);
        }
        assert_eq!(ChunkObjectStateRequest::decode(&body), Err(Error::Length));
    }
    for chunks in [vec![], vec![[1, 2]; 170], vec![[-1, 0]], vec![[0, 8192]]] {
        assert!(ChunkObjectStateRequest { chunks }.encode().is_err());
    }
    Ok(())
}

/// Checks row order for unloaded, partially loaded and six-cell grids.
///
/// # Errors
///
/// Propagates any unexpected rejection of a real map report.
///
/// # Panics
///
/// Fails on wrong loading bits, incorrect output bytes or accepted invalid fields.
#[test]
fn map_cells() -> Result<(), Error> {
    for (body, bits) in [
        (sample!("39-n4124"), 0),
        (sample!("39-m507"), 0b11000),
        (sample!("39-n4261"), 0b111111),
    ] {
        let map = ServerMap {
            center: [1200, 3400],
            loaded: std::array::from_fn(|i| bits & (1 << i) != 0),
        };
        assert_eq!(ServerMap::decode(body)?, map);
        assert_eq!(map.encode()?, body);
        coverage::record(body);
        reject(
            body,
            |bytes| ServerMap::decode(bytes).is_err(),
            &[(3, 1), (4, 255), (12, 12), (13, 2), (25, 1)],
        );
        assert!(
            ServerMap {
                center: [0, 65536],
                ..map
            }
            .encode()
            .is_err()
        );
    }
    Ok(())
}

/// Checks the 15-chunk layout derived from the client's grid calculation.
///
/// # Errors
///
/// Propagates an unexpected rejection of a supported map report.
///
/// # Panics
///
/// Fails on changed flag order, width loss or acceptance of unsupported grids.
#[test]
fn map_cells_fifteen() -> Result<(), Error> {
    let map = ServerMap::decode(sample!("39-m507"))?;
    let mut body = sample!("39-m507").to_vec();
    body[12] = 15;
    assert_eq!(ServerMap::decode_with_width(&body)?, (map, 15));
    assert_eq!(map.encode_with_width(15)?, body);
    reject(
        &body,
        |bytes| ServerMap::decode_with_width(bytes).is_err(),
        &[(12, 11), (12, 12), (12, 14), (12, 16), (12, 17)],
    );
    for width in [0, 11, 12, 14, 16, 17, u8::MAX] {
        assert!(map.encode_with_width(width).is_err());
    }
    Ok(())
}

/// Distinguishes requests, compact replies and the four fields of a full marker.
///
/// # Errors
///
/// Propagates unexpected rejection of a captured request or marker.
///
/// # Panics
///
/// Fails on direction confusion, incorrect identities, extra visibility or invalid strings.
#[test]
fn map_visibility() -> Result<(), Error> {
    let request = sample!("118-n4130");
    let player = OnlineId(4);
    assert_eq!(MapRequest::decode(request)?, MapRequest(player));
    assert_eq!(MapRequest::targets(request)?, [player]);
    assert_eq!(MapRequest(player).encode()?, request);
    assert!(MapMarker::decode(request).is_err());
    coverage::record(request);
    reject(
        request,
        |bytes| MapRequest::decode(bytes).is_err(),
        &[(4, 2), (5, 4)],
    );
    let identity = MarkerDetails {
        username: "TestUser",
        forename: "Jordan",
        surname: "ExampleSurname",
        access: "User",
        power: 0,
    };
    for (body, details) in [
        (sample!("118-n2732"), None),
        (sample!("118-n4132"), Some(identity)),
    ] {
        let marker = MapMarker {
            player,
            revision: 2,
            position: [1200.5, 3400.25],
            details,
        };
        assert!(MapMarker::decode(body)? == marker);
        assert_eq!(MapMarker::batch(&[marker])?, body);
        assert_eq!(marker.encode()?, body);
        assert!(MapRequest::decode(body).is_err());
        coverage::record(body);
        let edits = if details.is_some() {
            &[
                (3, 2),
                (5, 2),
                (6, 4),
                (8, 255),
                (10, 2),
                (12, 255),
                (12, 0),
                (50, 255),
                (54, 255),
                (64, 1),
            ][..]
        } else {
            &[(3, 1), (5, 0), (10, 255)][..]
        };
        reject(body, |bytes| MapMarker::decode(bytes).is_err(), edits);
        let invalid = MarkerDetails {
            username: "\t",
            ..identity
        };
        assert!(
            MapMarker {
                details: Some(invalid),
                ..marker
            }
            .encode()
            .is_err()
        );
    }
    Ok(())
}

/// Verifies a dry update and the sole server teleport, including a signed floor.
///
/// # Errors
///
/// Propagates errors in the supported weather and teleport examples.
///
/// # Panics
///
/// Fails on a coordinate mismatch, nonzero puddle acceptance or unchecked values.
#[test]
fn server_notifications() -> Result<(), Error> {
    let dry = sample!("192-n287");
    assert_eq!(SyncPuddles::decode(dry)?, SyncPuddles);
    assert_eq!(SyncPuddles.encode(), dry);
    coverage::record(dry);
    reject(
        dry,
        |bytes| SyncPuddles::decode(bytes).is_err(),
        &[(3, 128), (7, 1), (14, 1)],
    );
    let body = sample!("223-n5825");
    let teleport = Teleport {
        player: OnlineId(4),
        position: [1200.5, 3400.25, -1.0],
    };
    assert_eq!(Teleport::decode(body)?, teleport);
    assert_eq!(teleport.encode()?, body);
    coverage::record(body);
    reject(
        body,
        |bytes| Teleport::decode(bytes).is_err(),
        &[(3, 4), (5, 127), (9, 255), (13, 66)],
    );
    for position in [[f32::NAN, 0.0, 0.0], [0.0, 65536.0, 0.0], [0.0, 0.0, -33.0]] {
        assert!(
            Teleport {
                position,
                ..teleport
            }
            .encode()
            .is_err()
        );
    }
    Ok(())
}

/// Compares the three source discriminators, repetition and stress flags in both directions.
///
/// # Errors
///
/// Propagates any rejection of a supported captured noise.
///
/// # Panics
///
/// Fails on mismatched source fields, sound values or invalid parameters accepted as valid.
#[test]
fn noise_sources() -> Result<(), Error> {
    let zombie = SoundSource::Zombie(ZombieId(123));
    let player = SoundSource::Player(OnlineId(4));
    let unknown = SoundSource::Unknown;
    for (body, source, radius, volume, stress_humans, repeating, ignore, stress) in [
        (sample!("180-n14"), zombie, 20, 20, true, false, 4.0, 15.0),
        (sample!("180-n70"), zombie, 20, 20, true, false, 4.0, 15.0),
        (sample!("180-n134"), unknown, 9, 62, true, true, 0.0, 1.0),
        (sample!("180-n205"), unknown, 4, 21, false, true, 0.0, 1.0),
        (sample!("180-n558"), unknown, 10, 20, true, false, 4.0, 15.0),
        (sample!("180-n10124"), player, 8, 8, false, false, 0.0, 1.0),
        (sample!("180-n10126"), player, 8, 8, false, false, 0.0, 1.0),
        (
            sample!("180-n21644"),
            unknown,
            4,
            31,
            false,
            false,
            0.0,
            1.0,
        ),
    ] {
        let noise = WorldSoundPacket {
            position: [1200, 3400, 0],
            radius,
            volume,
            stress_humans,
            repeating,
            zombie_ignore_distance: ignore,
            stress_modifier: stress,
            source,
        };
        assert_eq!(WorldSoundPacket::decode(body)?, noise);
        assert_eq!(noise.encode()?, body);
        coverage::record(body);
        reject(
            body,
            |bytes| WorldSoundPacket::decode(bytes).is_err(),
            &[
                (3, 255),
                (14, 32),
                (15, 128),
                (19, 128),
                (23, 2),
                (24, 255),
                (28, 255),
                (32, 1 - body[32]),
                (33, 2),
                (34, 1),
                (35, 0),
                (36, 128),
                (38, 3),
            ],
        );
        assert!(
            WorldSoundPacket {
                stress_modifier: f32::INFINITY,
                ..noise
            }
            .encode()
            .is_err()
        );
        assert!(
            WorldSoundPacket {
                source: SoundSource::Zombie(ZombieId(-1)),
                ..noise
            }
            .encode()
            .is_err()
        );
    }
    Ok(())
}

/// Checks standalone cue playback and signed-byte Z in both directions.
///
/// # Errors
///
/// Propagates rejection of a captured standalone sound.
///
/// # Panics
///
/// Fails if keys or indices are misread or malformed fields are accepted.
#[test]
fn standalone_cues() -> Result<(), Error> {
    let cue = PlayWorldSound {
        position: [1200, 3400, -1],
        name: "SampleSound",
    };
    for body in [sample!("183-n558"), sample!("183-n15563")] {
        assert_eq!(PlayWorldSound::decode(body)?, cue);
        assert_eq!(cue.encode()?, body);
        coverage::record(body);
        reject(
            body,
            |bytes| PlayWorldSound::decode(bytes).is_err(),
            &[(3, 255), (11, 32), (12, 2), (14, b'/'), (14, 255), (28, 0)],
        );
    }
    for name in ["", "../sound", &"a".repeat(129)] {
        assert!(PlayWorldSound { name, ..cue }.encode().is_err());
    }
    Ok(())
}

/// Checks the captured V936 movement batch and the logged initial grid size.
///
/// # Errors
///
/// Propagates a rejected client request or invalid encoding.
///
/// # Panics
///
/// Fails on missing coordinates, a rejected 15-wide window or an accepted overflow.
#[test]
fn yard_chunk_window() -> Result<(), Error> {
    let movement = sample!("216-v936");
    let request = ChunkObjectStateRequest::decode(movement)?;
    assert_eq!(
        request.chunks,
        [
            [1937, 359],
            [1937, 367],
            [1937, 358],
            [1937, 368],
            [1937, 357],
            [1937, 369],
            [1937, 356],
            [1930, 370],
            [1931, 370],
            [1929, 370],
            [1932, 370],
            [1928, 370],
            [1933, 370],
            [1927, 370],
            [1934, 370],
            [1926, 370],
            [1935, 370],
            [1925, 370],
        ]
    );
    assert_eq!(request.encode()?, movement);
    coverage::record(movement);
    let captured = sample!("216-w189");
    let mut grid = ChunkObjectStateRequest {
        chunks: (0..225).map(|i| [1922 + i / 15, 356 + i % 15]).collect(),
    };
    let full = grid.encode()?;
    assert_eq!(full.len(), 907);
    assert_eq!(ChunkObjectStateRequest::decode(&full)?, grid);
    assert_eq!(full, captured);
    coverage::record(captured);
    reject(
        &full,
        |b| ChunkObjectStateRequest::decode(b).is_err(),
        &[(6, 196), (7, 32)],
    );
    grid.chunks.push([1920, 360]);
    assert!(grid.encode().is_err());
    let mut too_many = full;
    too_many[3..7].copy_from_slice(&452_i32.to_be_bytes());
    too_many.extend([0; 4]);
    assert!(ChunkObjectStateRequest::decode(&too_many).is_err());
    Ok(())
}

/// Checks the source-derived list framing independently of the captured single-player messages.
///
/// # Errors
///
/// Propagates rejected marker or request fields.
///
/// # Panics
///
/// Fails on count mismatches, interleaved headers, truncation or duplicate IDs.
#[test]
fn faction_marker_lists() -> Result<(), Error> {
    let request = [0x86, 0, 118, 0, 2, 0, 4, 0, 8];
    assert_eq!(MapRequest::targets(&request)?, [OnlineId(4), OnlineId(8)]);
    for end in 0..request.len() {
        assert!(MapRequest::targets(&request[..end]).is_err());
    }
    assert!(MapRequest::targets(&[request.as_slice(), &[0]].concat()).is_err());
    assert!(MapRequest::targets(&[0x86, 0, 118, 0, 2, 0, 4, 0, 4]).is_err());
    assert!(MapRequest::targets(&[0x86, 0, 118, 0, 129]).is_err());
    let first = MapMarker::decode(sample!("118-n2732"))?;
    let second = MapMarker {
        player: OnlineId(8),
        ..first
    };
    let body = MapMarker::batch(&[first, second])?;
    assert_eq!(&body[..6], &[0x86, 0, 118, 0, 0, 2]);
    assert_eq!(&body[6..18], &sample!("118-n2732")[6..]);
    assert_eq!(&body[18..20], &[0, 8]);
    assert_eq!(&body[20..], &sample!("118-n2732")[8..]);
    assert!(MapMarker::batch(&[first, first]).is_err());
    assert!(MapMarker::batch(&[]).is_err());
    assert!(MapMarker::batch(&[first, second, MapMarker::decode(sample!("118-n4132"))?]).is_err());
    Ok(())
}
