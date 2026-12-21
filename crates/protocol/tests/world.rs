//! Independent reference slices and dynamic boundaries for the world encoders.
use protocol::{
    login::{Error, PART_SIZE, RegionId},
    world::{ConnectionDetails, Dictionary, InitialState, Parts, Slot, spawn_region},
};

/// The captured first profession has eighteen points. Coordinates are sanitized.
///
/// # Panics
///
/// Fails on tag, file path, one-based array or count differences.
#[test]
fn region_table() {
    let mut jobs = vec![("chef".to_owned(), vec![[0, 0, 0]; 18])];
    jobs.extend((1..25).map(|id| (format!("job{id}"), vec![[1, 2, 0]])));
    let packet = spawn_region(RegionId(1), "Muldraugh, KY", &jobs).unwrap();
    assert_eq!(&packet[..7], &include_bytes!("fixtures/region.bin")[..7]);
    assert_eq!(&packet[7..172], include_bytes!("fixtures/world-region.bin"));
    assert_eq!(spawn_region(RegionId(0), "Map", &jobs), Err(Error::Index));
    jobs[0].1.resize(1024, [0, 0, 0]);
    assert_eq!(spawn_region(RegionId(1), "Map", &jobs), Err(Error::Length));
}

/// Builds a synthetic world with `count` items and `capacity` advertised slots.
///
/// # Errors
///
/// Propagates rejected dictionary sizes and invalid player limits.
fn transfer(count: usize, capacity: u8) -> Result<Parts, Error> {
    let names: Vec<_> = (0..count).map(|i| format!("item{i}")).collect();
    ConnectionDetails {
        capacity,
        options: &[("MaxPlayers".into(), capacity.to_string())],
        sandbox: &[("Zombies".into(), "4".into())],
        state: &InitialState {
            reset_id: 1234,
            last_wipe: 1_800_000_000,
            frequency: 90000,
            berry: "Base.BerryGeneric2".into(),
            mushroom: "Base.MushroomGeneric3".into(),
        },
        dictionary: Dictionary {
            items: &names,
            entities: &vec![String::from("entity"); 219],
            objects: &vec![String::from("object"); 46],
            sprites: &[("Sprite".into(), -7)],
            overlays: &[],
        },
    }
    .encode()
}

/// Reads one big-endian size at `start` from test bytes.
///
/// # Panics
///
/// Fails on a missing word or a size outside the host index range.
fn size(bytes: &[u8], start: usize) -> usize {
    usize::try_from(u32::from_be_bytes(
        bytes[start..start + 4].try_into().unwrap(),
    ))
    .unwrap()
}

/// Variable-length transfers retain role, erosion and registry wire layouts.
///
/// # Panics
///
/// Fails on wrong offsets, cross-slot leakage, a missing tail or incorrect framing.
#[test]
fn captured_fields_and_dynamic_lengths() {
    let parts = transfer(5093, 32).unwrap();
    let mut body = Vec::new();
    for index in 0..parts.count() {
        let packet = parts.part(index, Slot(0)).unwrap();
        assert_eq!(
            &packet[..5],
            &include_bytes!("fixtures/details-first.bin")[..5]
        );
        assert_eq!(size(&packet, 9), body.len());
        assert_eq!(size(&packet, 13), packet.len() - 17);
        if index + 1 < parts.count() {
            assert_eq!(size(&packet, 13), PART_SIZE);
        }
        body.extend_from_slice(&packet[17..]);
        if index + 1 == parts.count() {
            assert_eq!(body.len(), size(&packet, 5));
        }
    }
    assert_eq!(&body[..90], include_bytes!("fixtures/world-header.bin"));
    let climate = include_bytes!("fixtures/world-climate.bin");
    assert!(body.windows(climate.len()).any(|block| block == climate));
    let dict = include_bytes!("fixtures/world-dictionary.bin");
    let start = body.windows(dict.len()).position(|v| v == dict).unwrap();
    assert_eq!(size(&body, start - 4), body.len() - start);
    assert!(body.ends_with(b"\x00\x15DICTIONARY_PACKET_END"));
    assert_eq!(parts.part(0, Slot(31)).unwrap()[23], 31);
    assert_eq!(parts.part(0, Slot(0)).unwrap()[23], 0);
    assert_eq!(parts.part(0, Slot(32)), Err(Error::Index));
    assert_eq!(parts.part(usize::MAX, Slot(0)), Err(Error::Part));
    assert!(transfer(100, 2).unwrap().count() < parts.count());
    assert!(matches!(transfer(20000, 2), Err(Error::Part)));
    assert!(matches!(transfer(10, 0), Err(Error::Index)));
}
