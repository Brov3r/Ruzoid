//! Independent checks for generated stationary full updates and installed parts.

use protocol::{
    connected::OnlineId,
    equipment::ItemId,
    objects::VehicleId,
    reference::{
        Direction::Server,
        Value::{self, *},
        decode,
    },
    vehicles::car::{Car, FUEL_CAPACITY, HEIGHT, ITEM_SPAN, ITEM_TYPES},
};
use std::collections::HashSet;

/// Redacted stock full update. The reference fixture test records its coverage.
const SAMPLE: &[u8] = include_bytes!("fixtures/vehicles/car-normal.bin");

/// Returns the checked dictionary index for each required full `name`.
fn registry(name: &str) -> Option<i16> {
    Some(match name {
        "Base.TrunkDoor1" => 4628,
        "Base.NormalTrunk1" => 3263,
        "Base.NormalCarSeat1" => 3251,
        "Base.GloveBox1" => 1777,
        "Base.NormalGasTank1" => 3254,
        "Base.CarBattery1" => 982,
        "Base.ModernCarMuffler1" => 2812,
        "Base.EngineDoor1" => 1531,
        "Base.Windshield1" => 4889,
        "Base.RearWindshield1" => 3703,
        "Base.FrontWindow1" => 1664,
        "Base.RearWindow1" => 3700,
        "Base.FrontCarDoor1" => 1661,
        "Base.RearCarDoor1" => 3694,
        "Base.ModernTire1" => 2818,
        "Base.ModernBrake1" => 2809,
        "Base.ModernSuspension1" => 2815,
        "Base.LightBulb" => 2564,
        _ => return None,
    })
}

/// Returns an independent car at the stock sample's pose with no occupants.
fn parked() -> Car {
    Car {
        id: VehicleId(1),
        position: [10_657.5, 10_630.87],
        rotation: [1., 0.],
        color: [0.2, 0.4, 0.7],
        key_id: 0,
        mechanical_id: 72,
        first_item: ItemId(2000),
        fuel: 23.75,
        engine_running: false,
        hotwired: false,
        doors_open: [false; 4],
        passengers: [None; 4],
        driver_authority: None,
    }
}

/// Extracts part names from `fields` without counting equal container names.
fn part_names<'a>(fields: &[Value<'a>]) -> Vec<&'a str> {
    fields
        .windows(4)
        .filter_map(|s| match s {
            [Utf(name), Bool(true), F32(-1.0), Bool(_)] => Some(*name),
            _ => None,
        })
        .collect()
}

/// Compares the header, all part ordinals and the empty-seat tail with stock data.
///
/// # Panics
///
/// Fails on bad framing or an unexpected difference in shared fields.
#[test]
fn car_normal_stationary() {
    let body = parked().encode(registry).unwrap();
    assert_eq!(body.len(), 3700);
    // At this pose only engine quality differs before the part list.
    assert_eq!(&body[..105], &SAMPLE[..105]);
    assert_eq!(&body[105..109], &100_i32.to_be_bytes());
    assert_eq!(&body[109..122], &SAMPLE[109..122]);
    assert_eq!(&body[body.len() - 139..], &SAMPLE[5156..]);
    let fields = decode(&body, Server).unwrap();
    let observed = decode(SAMPLE, Server).unwrap();
    let names = part_names(&fields);
    assert_eq!(names, part_names(&observed));
    assert_eq!(names.len(), 41);
    assert_eq!(
        &names[2..6],
        [
            "SeatFrontLeft",
            "SeatFrontRight",
            "SeatRearLeft",
            "SeatRearRight"
        ]
    );
    assert_eq!(
        &names[19..23],
        [
            "DoorFrontLeft",
            "DoorFrontRight",
            "DoorRearLeft",
            "DoorRearRight"
        ]
    );
    let storage: Vec<_> = fields
        .windows(5)
        .filter_map(|s| match s {
            [Utf(name), Bool(true), I16(0), Bool(false), I32(cap)] => Some((*name, *cap)),
            _ => None,
        })
        .collect();
    assert_eq!(
        storage,
        [
            ("TruckBed", 55),
            ("SeatFrontLeft", 20),
            ("SeatFrontRight", 20),
            ("SeatRearLeft", 20),
            ("SeatRearRight", 20),
            ("GloveBox", 5)
        ]
    );
    let amounts: Vec<_> = fields
        .windows(3)
        .filter_map(|s| match s {
            [Utf("contentAmount"), U8(1), F64(amount)] => Some(*amount),
            _ => None,
        })
        .collect();
    assert_eq!(amounts, [0., 0., 0., 0., 0., 0., 23.75, 40., 40., 40., 40.]);
}

/// Verifies the independently known version-253 item mask and suffix of `bytes` at `part`.
///
/// # Panics
///
/// Fails on a missing field, a wrong size or disagreement with the installation.
fn installed(part: usize, bytes: &[u8]) {
    let (header, amount, max) = match part {
        1 => (0x60, Some(0.0_f32), Some(55_i32)),
        2..=5 => (0x60, Some(0.0), Some(20)),
        6 => (0x60, Some(0.0), Some(5)),
        7 => (0x60, Some(23.75), Some(49)),
        8 => (0x41, None, None),
        23..=26 => (0x60, Some(40.0), Some(40)),
        27..=30 => (0x40, None, Some(40)),
        _ => (0x40, None, None),
    };
    assert_eq!(bytes[2], 255);
    assert_eq!(bytes[7], header);
    let mut tail = &bytes[8..];
    if part == 8 {
        tail = tail.strip_prefix(&100_000_i32.to_be_bytes()).unwrap();
    }
    if let Some(amount) = amount {
        tail = tail.strip_prefix(&amount.to_be_bytes()).unwrap();
    }
    let mask = if max.is_some() {
        0x0220_2000_i32
    } else {
        0x0200_2000
    };
    tail = tail.strip_prefix(&mask.to_be_bytes()).unwrap();
    tail = tail.strip_prefix(&0.0_f32.to_be_bytes()).unwrap();
    if let Some(cap) = max {
        tail = tail.strip_prefix(&cap.to_be_bytes()).unwrap();
    }
    assert!(tail.is_empty());
}

/// Checks all bindings and unique IDs, including reserved gaps for built-in parts.
///
/// # Panics
///
/// Fails on a missing or duplicated item, wrong type, alias or malformed item body.
#[test]
fn car_normal_installed_items() {
    let mut keys = HashSet::new();
    let body = parked()
        .encode(|key| {
            assert!(keys.insert(key.to_owned()));
            registry(key)
        })
        .unwrap();
    assert_eq!(keys.len(), ITEM_TYPES.len());
    let expected = [
        4628, 3263, 3251, 3251, 3251, 3251, 1777, 3254, 982, -1, 2812, 1531, -1, 4889, 3703, 1664,
        1664, 3700, 3700, 1661, 1661, 3694, 3694, 2818, 2818, 2818, 2818, 2809, 2809, 2809, 2809,
        2815, 2815, 2815, 2815, -1, 2564, 2564, 2564, 2564, -1,
    ];
    let fields = decode(&body, Server).unwrap();
    let rows: Vec<_> = fields
        .windows(6)
        .filter(|s| matches!(s, [Utf(_), Bool(true), F32(-1.0), Bool(_), ..]))
        .collect();
    assert_eq!(rows.len(), expected.len());
    let mut seen = HashSet::new();
    for (index, (row, kind)) in rows.into_iter().zip(expected).enumerate() {
        if kind == -1 {
            assert!(matches!(row[3], Bool(false)));
            continue;
        }
        let [.., Bool(true), I32(size), Bytes(bytes)] = row else {
            panic!("missing item at {index}")
        };
        assert_eq!(usize::try_from(*size).unwrap(), bytes.len());
        assert_eq!(i16::from_be_bytes(bytes[..2].try_into().unwrap()), kind);
        let id = i32::from_be_bytes(bytes[3..7].try_into().unwrap());
        assert!(seen.insert(id));
        assert_eq!(id, 2000 + i32::try_from(index).unwrap());
        installed(index, bytes);
    }
    assert_eq!(seen.len(), 37);
}

/// Checks initial headlight and horn switches independently of four powered bulbs.
///
/// # Panics
///
/// Fails if either switch modifies another flag, an unpowered lamp glows or
/// the combined projection changes a saved panel, battery or occupant.
#[test]
fn car_normal_switches() {
    use protocol::vehicles::car::Switches;

    let mut car = parked();
    car.passengers[0] = Some(OnlineId(4));
    for (charge, powered) in [(0.0, false), (0.000001, false), (0.75, true)] {
        let base = car
            .encode_with_trunk_lock(registry, charge, true, false, true)
            .unwrap();
        for (headlights, horn) in [(false, false), (true, false), (false, true), (true, true)] {
            let switches = Switches {
                hood: true,
                trunk: false,
                trunk_locked: true,
                headlights,
                horn,
            };
            let mut body = car
                .encode_with_switches(registry, charge, switches)
                .unwrap();
            let mut expected = base.clone();
            expected[114] = u8::from(headlights);
            expected[116] = u8::from(horn);
            // The reference reader accepts only vacant tails. Check the real
            // seat bytes first, then isolate the switch records for comparison.
            let seats = body.len() - 8;
            assert_eq!(&body[seats..], &[0, 4, 255, 255, 255, 255, 255, 255]);
            assert_eq!(&body[seats..], &expected[seats..]);
            body[seats..].fill(255);
            expected[seats..].fill(255);
            let mut fields = decode(&expected, Server).unwrap();
            for name in [
                "HeadlightLeft",
                "HeadlightRight",
                "HeadlightRearLeft",
                "HeadlightRearRight",
            ] {
                let part = fields.iter().position(|v| *v == Utf(name)).unwrap();
                assert!(matches!(fields[part + 9], Bool(true)));
                assert!(matches!(fields[part + 10], Bool(false)));
                fields[part + 10] = Bool(headlights && powered);
            }
            assert!(decode(&body, Server).unwrap() == fields);
        }
    }
}

/// Checks six dictionary-backed items in the same group layout as the stock trunk.
///
/// # Errors
///
/// Propagates an incompatible dictionary, vehicle save or reference reader.
///
/// # Panics
///
/// Fails on reordered parts, wrong amounts, item substitutions or changed group sizes.
#[test]
fn car_normal_cargo() -> Result<(), Box<dyn std::error::Error>> {
    use protocol::{
        character::{Clothing, Definitions},
        vehicles::car::{Cargo, Switches},
    };
    let mut defs = Definitions::default();
    defs.register_plain("Paperclip", 3407, 10)?;
    let objects = (700..706)
        .map(|id| Clothing::loot(ItemId(id), "Paperclip", &defs))
        .collect::<Result<Vec<_>, _>>()?;
    let records = objects.iter().map(Clothing::item).collect::<Vec<_>>();
    let cargo = std::array::from_fn(|i| Cargo {
        items: std::slice::from_ref(&records[i]),
        weight: 0.01,
    });
    let body = parked().encode_with_cargo(registry, 1., Switches::default(), cargo)?;
    assert_eq!(body.len(), 3700 + 6 * 24);
    // The sample's trunk installation is one byte longer. Its child was
    // redacted, so compare group framing and the generated record separately.
    assert_eq!(&body[245..255], &SAMPLE[246..256]);
    assert_eq!(&body[255..271], objects[0].record());
    let fields = decode(&body, Server)?;
    for (record, name) in objects.iter().zip([
        "TruckBed",
        "SeatFrontLeft",
        "SeatFrontRight",
        "SeatRearLeft",
        "SeatRearRight",
        "GloveBox",
    ]) {
        let part = fields.iter().position(|v| *v == Utf(name)).unwrap();
        let Bytes(installed) = fields[part + 5] else {
            panic!("missing installation")
        };
        assert_eq!(&installed[8..12], &0.01_f32.to_be_bytes());
        assert!(
            fields[part + 7..part + 13]
                == [
                    Utf(name),
                    Bool(true),
                    I16(1),
                    I32(1),
                    I32(16),
                    Bytes(record.record()),
                ]
        );
        assert!(
            fields[part..]
                .windows(3)
                .find(|s| s[0] == Utf("contentAmount"))
                .is_some_and(|s| s[2] == F64(f64::from(0.01_f32)))
        );
    }
    Ok(())
}

/// Checks cargo admission limits and the amount clamp for an oversized seat item.
///
/// # Panics
///
/// Fails on a cross-part collision, invalid weight, invalid group or a changed size budget.
#[test]
fn car_normal_cargo_bounds() {
    use protocol::{
        equipment::Item,
        vehicles::car::{Cargo, MAX_CARGO_BYTES, Switches},
    };
    let save = |cargo| parked().encode_with_cargo(registry, 1., Switches::default(), cargo);
    let mut slots = [Cargo::default(); 6];
    assert_eq!(save(slots).unwrap(), parked().encode(registry).unwrap());
    slots[1].weight = 50.;
    assert!(save(slots).is_err());
    let item = Item {
        id: ItemId(900),
        registry: 3407,
        fields: &[0; 9],
    };
    let one = [item];
    slots[1].items = &one;
    let body = save(slots).unwrap();
    let fields = decode(&body, Server).unwrap();
    let seat = fields
        .iter()
        .position(|v| *v == Utf("SeatFrontLeft"))
        .unwrap();
    let Bytes(installed) = fields[seat + 5] else {
        panic!("missing seat")
    };
    assert_eq!(&installed[8..12], &20.0_f32.to_be_bytes());
    assert!(
        fields[seat..]
            .windows(3)
            .find(|s| s[0] == Utf("contentAmount"))
            .is_some_and(|s| s[2] == F64(20.0))
    );
    for weight in [f32::NAN, f32::INFINITY, -1.] {
        slots[1].weight = weight;
        assert!(save(slots).is_err());
    }
    slots[1].weight = 1.;
    slots[2] = slots[1];
    assert!(save(slots).is_err());
    slots[2] = Cargo::default();
    let duplicate = [item, item];
    slots[1].items = &duplicate;
    assert!(save(slots).is_err());
    let collision = [Item {
        id: ItemId(2040),
        ..item
    }];
    slots[1].items = &collision;
    assert!(save(slots).is_err());
    let mut batch = std::array::from_fn::<_, 4, _>(|i| Item {
        id: ItemId(800 + i32::try_from(i).unwrap()),
        fields: &[0; 4089],
        ..item
    });
    /// Fourth item's exact field budget after three maximum-sized groups.
    const REMAINING: usize = MAX_CARGO_BYTES - 3 * (4096 + 8) - 15;
    batch[3].fields = &[0; REMAINING];
    slots[1].items = &batch;
    assert_eq!(save(slots).unwrap().len(), 3700 + MAX_CARGO_BYTES);
    let mut oversized = batch;
    oversized[3].fields = &[0; REMAINING + 1];
    slots[1].items = &oversized;
    assert!(save(slots).is_err());
}

/// Verifies that opening either panel affects only the matching door's open bit.
///
/// # Panics
///
/// Fails if a panel index, side door, lock, battery charge or any unrelated
/// field changes, or an invalid charge passes through the panel API.
#[test]
fn car_normal_panels() {
    let mut car = parked();
    car.doors_open = [false, true, true, false];
    let base = car.encode_with_charge(registry, 0.75).unwrap();
    let fields = decode(&base, Server).unwrap();
    let part = |name| fields.iter().position(|v| *v == Utf(name)).unwrap();
    let hood = part("EngineDoor");
    let trunk = part("TrunkDoor");
    for (hood_open, trunk_open) in [(false, false), (true, false), (false, true), (true, true)] {
        let body = car
            .encode_with_panels(registry, 0.75, hood_open, trunk_open)
            .unwrap();
        let mut expected = fields.clone();
        expected[hood + 11] = Bool(hood_open);
        expected[trunk + 11] = Bool(trunk_open);
        assert!(decode(&body, Server).unwrap() == expected);
        if !hood_open && !trunk_open {
            assert_eq!(body, base);
        }
    }
    assert!(
        car.encode_with_panels(registry, f32::NAN, true, true)
            .is_err()
    );
}

/// Checks a closed, locked trunk independently of other open doors and battery charge.
///
/// # Panics
///
/// Fails on any change outside the lock field or a simultaneously open and locked trunk.
#[test]
fn car_normal_trunk_lock() {
    let mut car = parked();
    car.doors_open = [false, true, true, false];
    assert_eq!(&SAMPLE[163..167], &[1, 0, 0, 0]);
    for hood in [false, true] {
        let mut expected = car.encode_with_panels(registry, 0.75, hood, false).unwrap();
        for locked in [true, false] {
            expected[165] = u8::from(locked);
            let body = car
                .encode_with_trunk_lock(registry, 0.75, hood, false, locked)
                .unwrap();
            assert_eq!(body, expected);
            assert!(decode(&body, Server).is_ok());
        }
        assert!(
            car.encode_with_trunk_lock(registry, 0.75, hood, true, true)
                .is_err()
        );
    }
}

/// Checks idling before entry, unlocked individual doors, driver authority and a second occupant.
///
/// # Panics
///
/// Fails on a wrong authority pair, engine feature, closing-door flag or seat order.
#[test]
fn car_normal_control() {
    let mut car = Car {
        engine_running: true,
        doors_open: [true, false, false, true],
        position: [12.0, 12.25],
        rotation: [-0.6, 0.8],
        ..parked()
    };
    let empty = car.encode(registry).unwrap();
    let fields = decode(&empty, Server).unwrap();
    let doors: Vec<_> = fields
        .windows(14)
        .filter_map(|s| match s {
            [
                Utf(name),
                Bool(true),
                F32(-1.0),
                Bool(true),
                I32(16),
                Bytes(_),
                Bool(false),
                Bool(false),
                Bool(false),
                Bool(false),
                Bool(true),
                Bool(open),
                Bool(false),
                Bool(false),
            ] => Some((*name, *open)),
            _ => None,
        })
        .collect();
    assert_eq!(
        doors,
        [
            ("TrunkDoor", false),
            ("EngineDoor", false),
            ("DoorFrontLeft", true),
            ("DoorFrontRight", false),
            ("DoorRearLeft", false),
            ("DoorRearRight", true)
        ]
    );
    assert_eq!(&empty[5..9], &12_f32.to_be_bytes());
    assert_eq!(&empty[27..31], &12.0005_f32.to_be_bytes());
    assert_eq!(empty[84], 1);
    assert_eq!(&empty[101..105], &32_i32.to_be_bytes());
    let auth = empty.len() - 139;
    assert_eq!(&empty[auth - 48..auth - 44], &4000_i32.to_be_bytes());
    assert_eq!(&empty[auth..auth + 6], &[0, 0, 0, 0, 255, 255]);
    assert_eq!(&empty[auth + 16..auth + 28], &empty[5..17]);
    assert_eq!(&empty[auth + 28..auth + 44], &empty[48..64]);
    assert_eq!(&empty[auth + 56..auth + 60], &750_f32.to_be_bytes());
    car.driver_authority = Some(OnlineId(4));
    car.passengers = [car.driver_authority, None, Some(OnlineId(0)), None];
    let occupied = car.encode(registry).unwrap();
    assert_eq!(&occupied[auth..auth + 6], &[0, 0, 0, 3, 0, 4]);
    assert_eq!(
        &occupied[auth + 6..auth + 131],
        &empty[auth + 6..auth + 131]
    );
    assert_eq!(
        &occupied[occupied.len() - 9..],
        &[255, 0, 4, 255, 255, 0, 0, 255, 255]
    );
}

/// Keeps an existing hotwire distinct from physical keys and a running engine.
///
/// # Panics
///
/// Fails if changing only the wiring creates a key, turns the motor on or
/// modifies any field outside the second boolean after the final part.
#[test]
fn car_normal_hotwire() {
    let standard = parked().encode(registry).unwrap();
    let wired = Car {
        hotwired: true,
        ..parked()
    }
    .encode(registry)
    .unwrap();
    let flags = wired.len() - 139 - 68;
    assert_eq!(&standard[flags..flags + 4], &[0, 0, 0, 0]);
    assert_eq!(&wired[flags..flags + 4], &[0, 1, 0, 0]);
    assert_eq!(&standard[..flags], &wired[..flags]);
    assert_eq!(&standard[flags + 4..], &wired[flags + 4..]);
    assert_eq!(wired[84], 0);
    let fields = decode(&wired, Server).unwrap();
    assert!(fields.windows(6).any(|s| matches!(
        s,
        [
            Bool(false),
            Bool(false),
            Bool(true),
            Bool(false),
            Bool(false),
            F32(0.0)
        ]
    )));
}

/// A stopped car can have a driver while the server still controls its physics.
///
/// # Panics
///
/// Fails if seating is confused with authority, or a foreign driver is accepted.
#[test]
fn car_normal_driver_before_start() {
    let seated = Car {
        passengers: [Some(OnlineId(4)), None, None, None],
        ..parked()
    };
    let body = seated.encode(registry).unwrap();
    let auth = body.len() - 139;
    assert_eq!(&body[auth..auth + 6], &[0, 0, 0, 0, 255, 255]);
    assert_eq!(
        &body[body.len() - 8..],
        &[0, 4, 255, 255, 255, 255, 255, 255]
    );
    assert!(
        Car {
            driver_authority: Some(OnlineId(1)),
            ..seated
        }
        .encode(registry)
        .is_err()
    );
}

/// Checks battery save lengths, implicit one-use encoding, rounding and bounds.
///
/// # Panics
///
/// Fails on an out-of-range fraction, an incorrect count or shifted part boundaries.
#[test]
fn car_normal_battery_charge() {
    let car = parked();
    assert_eq!(
        car.encode(registry).unwrap(),
        car.encode_with_charge(registry, 1.0).unwrap()
    );
    for (charge, expected) in [
        (0.0, 0_i32),
        (0.000005, 1),
        (0.00001, 1),
        (0.000021, 2),
        (0.975, 97500),
        (1.0, 100000),
    ] {
        let body = car.encode_with_charge(registry, charge).unwrap();
        let fields = decode(&body, Server).unwrap();
        let (size, item) = fields
            .windows(6)
            .find_map(|s| match s {
                [
                    Utf("Battery"),
                    Bool(true),
                    F32(-1.),
                    Bool(true),
                    I32(size),
                    Bytes(item),
                ] => Some((*size, *item)),
                _ => None,
            })
            .unwrap();
        if expected == 1 {
            assert_eq!(size, 16);
            assert_eq!(item[7], 0x40);
        } else {
            assert_eq!(size, 20);
            assert_eq!(item[7], 0x41);
            assert_eq!(&item[8..12], &expected.to_be_bytes());
        }
        assert_eq!(&item[item.len() - 8..], &[2, 0, 32, 0, 0, 0, 0, 0]);
    }
    for charge in [-0.1, 1.001, f32::INFINITY, f32::NAN] {
        assert!(car.encode_with_charge(registry, charge).is_err());
    }
}

/// Rejects invalid registry, range, seating, pose and fuel inputs.
///
/// # Panics
///
/// Fails on a partial installation, unsafe input or an incorrect inclusive bound.
#[test]
fn car_normal_bounds() {
    let good = parked();
    for bad in [
        Car {
            id: VehicleId(-1),
            ..good
        },
        Car {
            id: VehicleId(i16::MAX),
            ..good
        },
        Car {
            mechanical_id: -1,
            ..good
        },
        Car { key_id: -1, ..good },
        Car {
            first_item: ItemId(0),
            ..good
        },
        Car {
            first_item: ItemId(i32::MAX - 39),
            ..good
        },
        Car { fuel: -0.1, ..good },
        Car {
            fuel: 49.01,
            ..good
        },
        Car {
            fuel: f32::NAN,
            ..good
        },
        Car {
            engine_running: true,
            fuel: 0.,
            ..good
        },
        Car {
            rotation: [0., 0.],
            ..good
        },
        Car {
            rotation: [f32::INFINITY, 0.],
            ..good
        },
        Car {
            position: [65536.0, 1.],
            ..good
        },
        Car {
            color: [1., -0.1, 0.4],
            ..good
        },
        Car {
            passengers: [Some(OnlineId(0)), None, None, None],
            engine_running: true,
            ..good
        },
        Car {
            driver_authority: Some(OnlineId(2)),
            ..good
        },
        Car {
            passengers: [None, Some(OnlineId(1)), Some(OnlineId(1)), None],
            ..good
        },
        Car {
            passengers: [None, None, Some(OnlineId(1024)), None],
            ..good
        },
    ] {
        assert!(bad.encode(registry).is_err());
    }
    assert!(good.encode(|_| None).is_err());
    assert!(good.encode(|_| Some(-1)).is_err());
    assert!(good.encode(|_| Some(0)).is_err());
    assert!(
        good.encode(|name| registry(name).filter(|_| name != "Base.LightBulb"))
            .is_err()
    );
    let last = Car {
        first_item: ItemId(i32::MAX - ITEM_SPAN + 1),
        fuel: FUEL_CAPACITY,
        ..good
    };
    assert!(last.encode(registry).is_ok());
    assert_eq!(HEIGHT, 0.33306);
}
