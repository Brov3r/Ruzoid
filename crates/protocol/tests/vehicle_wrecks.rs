//! Complete server-originated stationary wrecks without attached content.

mod coverage;

use protocol::{
    login::Error,
    objects::VehicleId,
    vehicles::wrecks::{Model, Wreck},
};

/// Identifies the sanitized SUV and its measured static transform.
const SUV: Wreck = Wreck {
    id: VehicleId(7),
    model: Model::Suv,
    position: [10_760.743, 10_522.022],
    rotation: [-0.544_492_24, 0.838_765_86],
    color: [0.012_619_112, 0.853_963_55, 0.581_549_1],
    key_id: 101,
    mechanical_id: 102,
};

/// Verifies the empty-passenger projection against the original SUV in frame 2967.
///
/// # Errors
///
/// Propagates rejection of the observed position or vehicle identity.
///
/// # Panics
///
/// Fails on an invalid boundary, altered height or a spurious passenger.
#[test]
fn parked_refresh() -> Result<(), Error> {
    use protocol::vehicles::wrecks::empty_passengers;
    let sample = include_bytes!("fixtures/vehicles/no-places.bin");
    assert_eq!(&empty_passengers(VehicleId(228), SUV.position)?, sample);
    coverage::record(sample);
    for id in [-1, i16::MAX] {
        assert!(empty_passengers(VehicleId(id), SUV.position).is_err());
    }
    for n in [-1.0, 65536.0, f32::NAN, f32::INFINITY] {
        assert!(empty_passengers(SUV.id, [0.0, n]).is_err());
    }
    Ok(())
}

/// Checks frame 5532 and the later trip's frames 5674 and 5842 byte for byte.
///
/// # Errors
///
/// Propagates an unexpected encoder rejection.
///
/// # Panics
///
/// Fails on differences in the save, orientation, wheel samples or passenger tail.
#[test]
fn parked_wrecks() -> Result<(), Error> {
    let pickup = Wreck {
        model: Model::PickupSpecial,
        position: [10_772.982, 10_522.926],
        rotation: [-0.728_056_6, 0.685_517],
        color: [0.265_639_13, 0.061_950_415, 0.234_287_74],
        ..SUV
    };
    let pickup_van = Wreck {
        model: Model::PickupVan,
        position: [100.0, 200.0],
        rotation: [0.989_930_15, 0.141_556_72],
        color: [0.014_343_346_5, 0.918_123_5, 0.590_792_9],
        ..SUV
    };
    let car = Wreck {
        model: Model::CarNormal,
        position: [100.0, 200.0],
        rotation: [-0.629_049_06, 0.777_365_6],
        color: [0.005_944_316_7, 0.957_408_25, 0.757_887_96],
        ..SUV
    };
    for (record, sample) in [
        (
            SUV,
            include_bytes!("fixtures/vehicles/suv-burnt.bin").as_slice(),
        ),
        (
            pickup,
            include_bytes!("fixtures/vehicles/pickup-special-burnt.bin").as_slice(),
        ),
        (
            pickup_van,
            include_bytes!("fixtures/vehicles/pickup-van-burnt.bin").as_slice(),
        ),
        (
            car,
            include_bytes!("fixtures/vehicles/car-normal-burnt.bin").as_slice(),
        ),
    ] {
        let body = record.encode()?;
        assert_eq!(body.len(), sample.len());
        assert_eq!(body.iter().zip(sample).position(|(a, b)| a != b), None);
        coverage::record(sample);
    }
    Ok(())
}

/// Rejects invalid identities, nonfinite transforms and unsupported rotations.
///
/// # Panics
///
/// Fails if a bad parked record can be published.
#[test]
fn invalid_parked_wrecks() {
    for invalid in [
        Wreck {
            id: VehicleId(-1),
            ..SUV
        },
        Wreck {
            id: VehicleId(i16::MAX),
            ..SUV
        },
        Wreck {
            position: [65536.0, 0.0],
            ..SUV
        },
        Wreck {
            position: [0.0, f32::NAN],
            ..SUV
        },
        Wreck {
            rotation: [0.1, 0.1],
            ..SUV
        },
        Wreck {
            rotation: [f32::NAN, 1.0],
            ..SUV
        },
        Wreck {
            color: [0., 0., 1.1],
            ..SUV
        },
        Wreck { key_id: -1, ..SUV },
        Wreck {
            mechanical_id: -1,
            ..SUV
        },
    ] {
        assert!(invalid.encode().is_err());
    }
}
