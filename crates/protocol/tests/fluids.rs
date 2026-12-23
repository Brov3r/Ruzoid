//! Synthetic checks of the Build 42.23.0 fluid writers, excluded from fixture coverage.

use protocol::{
    equipment::{Actor, ItemId, Packet, Source},
    fluids::{Error, Fluid, FluidContainer, Portion},
    reference::{self, Direction, Value},
};

/// Half a litre of clean water in a default container the player may empty.
const WATER: &[u8] = &[0, 0x46, 1, 1, 0x3f, 0, 0, 0];

/// Three portions, a colour override and a rain setting, in saved field order.
const MIXTURE: &[u8] = &[
    3, 0x63, 0x40, 0, 0, 0, 3, // Flag word, two litres, three constituents.
    5, 4, 0xff, 0x80, 0, 0x3e, 0x80, 0, 0, // Tainted water, 0.25 L.
    1, 2, 0x3f, 0x80, 0, 0, // Petrol, 1 L.
    1, 1, 0x3f, 0x40, 0, 0, // Water, 0.75 L.
    0x3f, 0, 0, 0, // Rain collection setting.
];

/// Checks independent byte examples for the empty, one-fluid and counted forms.
///
/// # Panics
///
/// Fails on changed defaults, field order, IDs, colours, values or record bounds.
#[test]
fn component_layouts() {
    let empty = FluidContainer {
        capacity: 1.0,
        contents: Vec::new(),
        input_locked: false,
        can_player_empty: false,
        hidden_amount: false,
        rain_catcher: None,
    };
    let water = FluidContainer {
        contents: vec![Portion {
            fluid: Fluid::Water,
            amount: 0.5,
            color: None,
        }],
        can_player_empty: true,
        ..empty.clone()
    };
    let mixture = FluidContainer {
        capacity: 2.0,
        contents: vec![
            Portion {
                fluid: Fluid::TaintedWater,
                amount: 0.25,
                color: Some([255, 128, 0]),
            },
            Portion {
                fluid: Fluid::Petrol,
                amount: 1.0,
                color: None,
            },
            Portion {
                fluid: Fluid::Water,
                amount: 0.75,
                color: None,
            },
        ],
        input_locked: true,
        can_player_empty: true,
        hidden_amount: true,
        rain_catcher: Some(0.5),
    };
    for (bytes, expected) in [(&[0, 0][..], empty), (WATER, water), (MIXTURE, mixture)] {
        assert_eq!(FluidContainer::decode(bytes).unwrap(), expected);
        assert_eq!(expected.encode().unwrap(), bytes);
        for end in 0..bytes.len() {
            assert!(FluidContainer::decode(&bytes[..end]).is_err());
        }
        assert_eq!(
            FluidContainer::decode(&[bytes, &[0]].concat()),
            Err(Error::Length)
        );
    }
}

/// Rejects unsupported extensions and noncanonical layouts before treating bytes as liquid.
///
/// # Panics
///
/// Fails on invalid masks, counts, instance flags, type IDs or numerical ranges.
#[test]
fn invalid_component_fields() {
    for mask in [4_u16, 8, 16, 128, 1024, 0xffff] {
        assert!(FluidContainer::decode(&mask.to_be_bytes()).is_err());
    }
    for count in [0, 1, 4, 8, 128, 255] {
        let mut bytes = MIXTURE.to_vec();
        bytes[6] = count;
        assert!(FluidContainer::decode(&bytes).is_err());
    }
    for (offset, value) in [(2, 0), (2, 2), (2, 3), (2, 9), (3, 3), (3, 127)] {
        let mut bytes = WATER.to_vec();
        bytes[offset] = value;
        assert!(FluidContainer::decode(&bytes).is_err());
    }
    let mut repeated = MIXTURE.to_vec();
    repeated[8] = 2;
    assert_eq!(FluidContainer::decode(&repeated), Err(Error::Field));
    for invalid in [0.0_f32, -1.0, f32::INFINITY, f32::NAN] {
        for offset in [2, 12, 18, 24, 28] {
            let mut bytes = MIXTURE.to_vec();
            bytes[offset..offset + 4].copy_from_slice(&invalid.to_be_bytes());
            assert_eq!(FluidContainer::decode(&bytes), Err(Error::Field));
        }
    }
    for invalid in [0.049_f32, 1.0, 1.75] {
        let mut bytes = MIXTURE.to_vec();
        bytes[2..6].copy_from_slice(&invalid.to_be_bytes());
        assert_eq!(FluidContainer::decode(&bytes), Err(Error::Field));
    }
    let mut value = FluidContainer::decode(WATER).unwrap();
    value.contents[0].amount = 2.0;
    assert_eq!(value.encode(), Err(Error::Field));
    value.contents[0].amount = 0.1;
    value.contents.push(value.contents[0]);
    assert_eq!(value.encode(), Err(Error::Field));
    value.contents.resize(4, value.contents[0]);
    assert_eq!(value.encode(), Err(Error::Length));
}

/// Validates the exact boundary between a 136 component, heat and trailing status flags.
///
/// # Panics
///
/// Fails if the component consumes later fields or bypasses validation in either direction.
#[test]
fn item_stats_component() {
    let header = [
        0x86, 0, 136, 7, 0, 0, // Primary or online zero inventory.
        0, 0, 0, 7, 0, 0, 0, 10, 0, 0, 0, 1, // Instance, condition and uses.
        0x3f, 0, 0, 0, 1, // Remaining fraction and component presence.
    ];
    let trailer = [0x3f, 0x80, 0, 0, 0, 1, 0x40, 0, 0, 0];
    let bytes = [header.as_slice(), MIXTURE, &trailer].concat();
    let expected = [
        Value::U8(7),
        Value::I16(0),
        Value::I32(7),
        Value::I32(10),
        Value::I32(1),
        Value::F32(0.5),
        Value::Bool(true),
        Value::Bytes(MIXTURE),
        Value::F32(1.0),
        Value::Bool(false),
        Value::Bool(true),
        Value::F32(2.0),
    ];
    for direction in [Direction::Server, Direction::Client] {
        assert!(reference::decode(&bytes, direction).unwrap() == expected);
        assert_eq!(reference::encode(136, direction, &expected).unwrap(), bytes);
        for end in 0..bytes.len() {
            assert!(reference::decode(&bytes[..end], direction).is_err());
        }
        let mut bad = bytes.clone();
        bad[header.len() + 8] = 2;
        assert!(reference::decode(&bad, direction).is_err());
        let mut long = bytes.clone();
        long.push(0);
        assert!(reference::decode(&long, direction).is_err());
    }
}

/// Checks a non-sharpenable 149 inventory item with a fluid and no mod table.
///
/// # Panics
///
/// Fails on wrong owner or instance, a consumed status flag or malformed framing.
#[test]
fn item_fields_component() {
    let mut header = vec![0x86, 0, 149, 0, 0, 7, 0, 0, 0, 0, 0, 7];
    for value in [10_i32, 10, -1, 1, 0, 0] {
        header.extend(value.to_be_bytes());
    }
    header.extend([0; 14]); // Taint, three levels, custom colour flag.
    header.extend([0xff; 4]);
    for value in [0.0_f32, 1.0, 1.0] {
        header.extend(value.to_be_bytes());
    }
    header.extend([0; 6]); // Read count, no custom name, zero pages.
    header.extend([0xff; 4]); // Attached slot.
    header.extend([0, 0, 0, 0, 1]); // Two empty strings and fluid present.
    let bytes = [header.as_slice(), WATER, &[0, 1, 0, 0, 0]].concat();
    for source in [Source::Client, Source::Server] {
        let packet = Packet::decode(&bytes, source).unwrap();
        assert!(
            matches!(packet, Packet::ItemFields { item: ItemId(7), actor, fields }
            if fields == &bytes[12..] && (actor == Actor::Primary) == (source == Source::Client))
        );
        assert_eq!(packet.encode().unwrap(), bytes);
        for end in 0..bytes.len() {
            assert!(Packet::decode(&bytes[..end], source).is_err());
        }
        let mut bad = bytes.clone();
        bad[header.len() + 3] = 3;
        assert!(Packet::decode(&bad, source).is_err());
        let mut long = bytes.clone();
        long.push(0);
        assert!(Packet::decode(&long, source).is_err());
    }
}

/// Extra liquid may not disappear when adding a small volume to a full litre.
///
/// # Panics
///
/// Fails if float rounding hides an overfilled component.
#[test]
fn fractional_overfill() {
    let mut container = FluidContainer::decode(WATER).unwrap();
    container.contents[0].amount = 1.0;
    container.contents.push(Portion {
        fluid: Fluid::Petrol,
        color: None,
        amount: 1.0e-8,
    });
    assert_eq!(container.encode(), Err(Error::Field));
}
