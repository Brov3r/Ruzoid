//! Recorded climate commands, component updates and CarNormal save boundaries.

mod coverage;

use protocol::{
    equipment::ItemId,
    objects::VehicleId,
    reference::{
        Direction::{Client, Server},
        Value::{Bool, F32, F64, I8, I16, I32, U8, U16, Utf},
        decode, encode,
    },
    vehicles::{
        car::{Car, Cargo, ITEM_TYPES, Switches},
        heater::{Heater, command},
        updates::{Authority, Update},
    },
};

/// Original primary-slot request from the local Ruzoid road drive.
const REQUEST: &[u8] = include_bytes!("fixtures/vehicles/heater-command.bin");
/// Server settings of a different vehicle in the earlier drive.
const ENABLED: &[u8] = include_bytes!("fixtures/vehicles/trip-heater.bin");
/// Later deactivation with the same neutral dial.
const DISABLED: &[u8] = include_bytes!("fixtures/vehicles/trip-heater-off.bin");

/// Verifies the two command entries, direction, slot and exact framing.
///
/// # Panics
///
/// Fails if the captured command changes or malformed arguments are accepted.
#[test]
fn primary_heater_command() {
    let fields = [
        I8(0),
        Utf("vehicle"),
        Utf("toggleHeater"),
        Bool(true),
        I32(2),
        U8(0),
        Utf("on"),
        U8(3),
        Bool(true),
        U8(0),
        Utf("temp"),
        U8(1),
        F64(0.0),
    ];
    assert_eq!(
        command(REQUEST),
        Some(Heater {
            active: true,
            temperature: 0
        })
    );
    assert!(decode(REQUEST, Client).unwrap() == fields);
    assert_eq!(encode(198, Client, &fields).unwrap(), REQUEST);
    assert!(decode(REQUEST, Server).is_err());
    coverage::record(REQUEST);
    for end in 0..REQUEST.len() {
        assert!(command(&REQUEST[..end]).is_none());
    }
    assert!(command(&[REQUEST, &[0]].concat()).is_none());
    for at in 0..REQUEST.len() {
        let mut bad = REQUEST.to_vec();
        bad[at] ^= 0x80;
        assert!(command(&bad).is_none());
    }
    let mut bad = REQUEST.to_vec();
    bad[3] = 1;
    assert!(command(&bad).is_none());
    bad[3] = 0;
    bad[38] = 2;
    assert!(command(&bad).is_none());
}

/// Matches the complete stock updates with the separately verified CarNormal part map.
///
/// # Panics
///
/// Fails if a recorded field changes, a body accepts padding or CarNormal
/// uses the other model's component number.
#[test]
fn heater_updates_use_model_part_numbers() {
    for (sample, active, position) in [
        (ENABLED, true, [11_277.551, 6625.369, 0.3154758]),
        (DISABLED, false, [11_277.552, 6625.371, 0.31287092]),
    ] {
        let [x, y, z] = position;
        let fields = [
            I16(222),
            F32(x),
            F32(y),
            F32(z),
            U16(16),
            I16(45),
            U8(1),
            U16(41),
            U8(11),
            U16(38),
            I32(2),
            U8(0),
            Utf("temperature"),
            U8(1),
            F64(0.0),
            U8(0),
            Utf("active"),
            U8(3),
            Bool(active),
            U8(255),
            U8(255),
        ];
        assert!(decode(sample, Server).unwrap() == fields);
        assert_eq!(encode(70, Server, &fields).unwrap(), sample);
        assert!(decode(sample, Client).is_err());
        coverage::record(sample);
        for end in 0..sample.len() {
            assert!(decode(&sample[..end], Server).is_err());
        }
        assert!(decode(&[sample, &[0]].concat(), Server).is_err());
        let update = Update::new(VehicleId(222), position);
        let generated = update
            .encode_heater(Heater {
                active,
                temperature: 0,
            })
            .unwrap();
        assert_eq!(&generated[..24], &sample[..24]);
        assert_eq!(generated[24], 12);
        assert_eq!(&generated[25..], &sample[25..]);
        assert!(decode(&generated, Server).is_ok());
    }
}

/// Accepts only the seven dial positions, expressed as canonical doubles.
///
/// # Panics
///
/// Fails if the UI and encoder disagree or an unrelated change enters the projection.
#[test]
fn only_stock_heater_positions() {
    let mut update = Update::new(VehicleId(3), [50.5, 65.5, 0.33306]);
    for temperature in i8::MIN..=i8::MAX {
        for active in [false, true] {
            let heater = Heater {
                active,
                temperature,
            };
            let allowed = matches!(temperature, -25 | -15 | -8 | 0 | 8 | 15 | 25);
            assert_eq!(heater.is_valid(), allowed);
            let mut input = REQUEST.to_vec();
            input[38] = u8::from(active);
            input[47..].copy_from_slice(&f64::from(temperature).to_be_bytes());
            assert_eq!(command(&input), allowed.then_some(heater));
            let result = update.encode_heater(heater);
            assert_eq!(result.is_ok(), allowed);
            if let Ok(body) = result {
                assert_eq!(&body[46..54], &input[47..]);
                assert_eq!(body[64], input[38]);
            }
        }
    }
    for temp in [
        0.01,
        7.999,
        -0.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        let mut input = REQUEST.to_vec();
        input[47..].copy_from_slice(&temp.to_be_bytes());
        assert!(command(&input).is_none());
    }
    update.authority = Some(Authority::Server);
    assert!(update.encode_heater(Heater::default()).is_err());
    update.authority = None;
    update.position[0] = f32::NAN;
    assert!(update.encode_heater(Heater::default()).is_err());
    update.position[0] = 1.0;
    update.vehicle = VehicleId(-1);
    assert!(update.encode_heater(Heater::default()).is_err());
}

/// Checks that a save inserts exactly one settings table and preserves later parts.
///
/// # Panics
///
/// Fails if the heater moves, changes unrelated part bytes or stays active
/// on an unpowered, keyless vehicle.
#[test]
fn car_normal_restores_heater_and_preserves_every_other_field() {
    let stock = include_bytes!("fixtures/vehicles/car-normal.bin");
    let fields = decode(stock, Server).unwrap();
    let names = fields
        .windows(4)
        .filter_map(|s| match s {
            [Utf(name), Bool(true), F32(-1.0), Bool(_)] => Some(*name),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(&names[11..14], &["EngineDoor", "Heater", "Windshield"]);
    let mut car = Car {
        id: VehicleId(3),
        position: [50.5, 65.5],
        rotation: [1., 0.],
        color: [0.2, 0.4, 0.8],
        key_id: 17,
        mechanical_id: 21,
        first_item: ItemId(2000),
        fuel: 20.,
        engine_running: true,
        hotwired: true,
        doors_open: [false; 4],
        passengers: [None; 4],
        driver_authority: None,
    };
    let registry = |key: &str| i16::try_from(ITEM_TYPES.iter().position(|v| *v == key)?).ok();
    let settings = |car: Car, state| {
        car.encode_with_climate(
            registry,
            1.,
            Switches::default(),
            [Cargo::default(); 6],
            state,
        )
    };
    let bare = car.encode(registry).unwrap();
    assert_eq!(bare, settings(car, None).unwrap());
    let marker = bare.windows(6).position(|s| s == b"Heater").unwrap() + 13;
    assert_eq!(bare[marker], 0);
    let on = command(REQUEST).unwrap();
    let saved = settings(car, Some(on)).unwrap();
    assert_eq!(saved.len(), 3738);
    assert_eq!(&saved[..marker], &bare[..marker]);
    assert_eq!(saved[marker], 1);
    assert_eq!(&saved[marker + 1..marker + 39], &ENABLED[27..65]);
    assert_eq!(&saved[marker + 39..], &bare[marker + 1..]);
    assert!(decode(&saved, Server).is_ok());
    assert!(
        settings(
            car,
            Some(Heater {
                active: true,
                temperature: 9
            })
        )
        .is_err()
    );
    car.engine_running = false;
    assert!(settings(car, Some(on)).is_err());
    let retained = Heater {
        active: false,
        temperature: -15,
    };
    let stopped = settings(car, Some(retained)).unwrap();
    let delta = Update::new(car.id, [50.5, 65.5, 0.33306])
        .encode_heater(retained)
        .unwrap();
    assert_eq!(&stopped[marker + 1..marker + 39], &delta[27..65]);
    assert!(decode(&stopped, Server).is_ok());
}
