//! Invariants of the compact fleet and its shared declarations.

use super::*;

/// Initializes disjoint vehicle scripts and component-free wreck candidates.
///
/// # Errors
///
/// Propagates an invalid model or fixture identifier.
fn fleet() -> Result<Fleet, Error> {
    let parts = [
        "SeatFrontLeft".to_owned(),
        "Engine".into(),
        "TrailerTrunk".into(),
    ];
    let seats = ["FrontLeft".to_owned()];
    let mut catalog = Catalog::new(&parts, &seats)?;
    catalog.register("CarNormal", &parts[..2], &seats)?;
    catalog.register("Trailer", &parts[2..], &[])?;
    catalog.register("SUVBurnt", &[], &[])?;
    catalog.register("PickupSpecialBurnt", &[], &[])?;
    catalog.register("CarNormalBurnt", &[], &[])?;
    catalog.register("PickUpVanBurnt", &[], &[])?;
    catalog.register("VanBurnt", &[], &[])?;
    Ok(Fleet::new(Arc::new(catalog)))
}

/// Returns a static wreck with independent identifiers and a unit rotation.
fn wreck() -> Wreck {
    Wreck {
        rotation: [-0.6, 0.8],
        color: [0.0, 0.5, 1.0],
        key_id: 0,
        mechanical_id: i32::MAX,
    }
}

/// Checks both inclusive search boundaries and remote passenger exclusion.
///
/// # Errors
///
/// Propagates valid model, parked vehicle or passenger initialization errors.
///
/// # Panics
///
/// Fails if an unmodeled vehicle shadow or seated actor can authorize a door change.
#[test]
fn door_clearance_includes_all_parked_models() -> Result<(), Error> {
    let mut vehicles = fleet()?;
    let actor = PlayerId(9);
    assert!(!vehicles.door_clear([-1, 0], actor));
    assert!(vehicles.door_clear([16, 16], actor));
    vehicles.restore(1, "CarNormal", [8.5, 8.5, 0.0])?;
    assert!(!vehicles.door_clear([16, 16], actor));
    assert!(vehicles.door_clear([17, 16], actor));
    vehicles.restore(2, "SUVBurnt", [31.9, 31.9, 0.0])?;
    assert!(!vehicles.door_clear([17, 16], actor));
    assert!(vehicles.door_clear([17, 15], actor));
    vehicles.seat(1, "FrontLeft", actor)?;
    assert!(!vehicles.door_clear([17, 15], actor));
    assert!(vehicles.door_clear([17, 15], PlayerId(10)));
    Ok(())
}

/// Checks explicit membership at chunk edges and separation of ordinary rows.
///
/// # Errors
///
/// Propagates valid model, parked vehicle and wreck initialization failures.
///
/// # Panics
///
/// Fails on unexpected allocations, wrong chunk membership or an overwritten wreck.
#[test]
fn wreck_index_uses_explicit_records_and_eight_tile_chunks() -> Result<(), Error> {
    let mut vehicles = fleet()?;
    for (id, model, position) in [
        (0, "SUVBurnt", [-0.0, 7.999, 0.0]),
        (1, "PickupSpecialBurnt", [7.999, 1.0, 0.0]),
        (2, "SUVBurnt", [8.0, 16.0, 0.0]),
        (3, "SUVBurnt", [1.0, 1.0, 0.0]),
        (32766, "SUVBurnt", [65535.5, 65535.5, 0.0]),
    ] {
        vehicles.restore(id, model, position)?;
    }
    assert_eq!(
        vehicles.wrecks.capacity() + vehicles.wreck_chunks.capacity(),
        0
    );
    for id in [1, 0, 2, 32766] {
        vehicles.restore_wreck(id, wreck())?;
    }
    let changed = Wreck {
        key_id: 42,
        ..wreck()
    };
    assert_eq!(vehicles.restore_wreck(1, changed), Err(Error::Instance));
    assert_eq!(vehicles.wreck(1), Some(&wreck()));
    assert_eq!(vehicles.wreck(3), None);
    let ids = |chunk| {
        vehicles
            .wrecks_at(chunk)
            .map(|row| row.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids([0, 0]), [1, 0]);
    assert_eq!(ids([1, 2]), [2]);
    assert_eq!(ids([8191, 8191]), [32766]);
    for empty in [
        [2, 1],
        [0, -1],
        [8192, 8192],
        [65536, 0],
        [i32::MIN, i32::MAX],
    ] {
        assert!(ids(empty).is_empty());
    }
    Ok(())
}

/// Rejects invalid transforms and unknown, elevated or component-bearing owners.
///
/// # Errors
///
/// Propagates valid model and parked vehicle initialization failures.
///
/// # Panics
///
/// Fails if a rejected record changes either index or a changed script is trusted.
#[test]
fn wreck_restore_requires_verified_model_and_state() -> Result<(), Error> {
    let mut vehicles = fleet()?;
    vehicles.restore(1, "SUVBurnt", [3.0, 4.0, 0.0])?;
    vehicles.restore(2, "SUVBurnt", [3.0, 4.0, 0.25])?;
    vehicles.restore(3, "VanBurnt", [3.0, 4.0, 0.0])?;
    for id in [-1, 0, 2, 3, 32767] {
        assert_eq!(vehicles.restore_wreck(id, wreck()), Err(Error::Instance));
    }
    for rotation in [
        [0.0, 0.0],
        [1.0, 1.0],
        [0.0, 0.99999],
        [f32::NAN, 1.0],
        [1.0, f32::INFINITY],
    ] {
        assert!(
            vehicles
                .restore_wreck(
                    1,
                    Wreck {
                        rotation,
                        ..wreck()
                    }
                )
                .is_err()
        );
    }
    for color in [[-0.1, 0.0, 0.0], [0.0, 1.1, 0.0], [1.0, 0.0, f32::NAN]] {
        assert!(
            vehicles
                .restore_wreck(1, Wreck { color, ..wreck() })
                .is_err()
        );
    }
    for invalid in [
        Wreck {
            key_id: -1,
            ..wreck()
        },
        Wreck {
            mechanical_id: -1,
            ..wreck()
        },
    ] {
        assert!(vehicles.restore_wreck(1, invalid).is_err());
    }
    assert_eq!(vehicles.wreck(1), None);
    assert_eq!(vehicles.wrecks_at([0, 0]).count(), 0);
    vehicles.restore_wreck(
        1,
        Wreck {
            rotation: [0.0, 0.999999],
            ..wreck()
        },
    )?;

    let parts = ["SeatFrontLeft".to_owned()];
    let seats = ["FrontLeft".to_owned()];
    let mut catalog = Catalog::new(&parts, &seats)?;
    catalog.register("SUVBurnt", &parts, &[])?;
    catalog.register("PickupSpecialBurnt", &parts, &seats)?;
    catalog.register("CarNormalBurnt", &parts, &[])?;
    catalog.register("PickUpVanBurnt", &parts, &seats)?;
    let mut changed = Fleet::new(Arc::new(catalog));
    for (id, model) in [
        (0, "SUVBurnt"),
        (1, "PickupSpecialBurnt"),
        (2, "CarNormalBurnt"),
        (3, "PickUpVanBurnt"),
    ] {
        changed.restore(id, model, [1.0, 1.0, 0.0])?;
        assert_eq!(changed.restore_wreck(id, wreck()), Err(Error::Instance));
    }
    Ok(())
}

/// Verifies both additional wrecks remain in their exact chunk at integral coordinates.
///
/// # Errors
///
/// Propagates valid model, parked vehicle or wreck restoration failures.
///
/// # Panics
///
/// Fails if either observed model becomes unavailable or its position is clamped.
#[test]
fn wreck_trip_models_keep_integral_positions() -> Result<(), Error> {
    let mut vehicles = fleet()?;
    let position = [100.0, 200.0, 0.0];
    for (id, model) in [(0, "CarNormalBurnt"), (1, "PickUpVanBurnt")] {
        vehicles.restore(id, model, position)?;
        vehicles.restore_wreck(id, wreck())?;
    }
    let records = vehicles
        .wrecks_at([12, 25])
        .map(|(id, vehicle, _)| (id, vehicle.model(), vehicle.position()))
        .collect::<Vec<_>>();
    assert_eq!(
        records,
        [
            (0, "CarNormalBurnt", position),
            (1, "PickUpVanBurnt", position)
        ]
    );
    Ok(())
}

/// Checks dictionary bounds, conflicting names and exact seat-part references.
///
/// # Errors
///
/// Propagates unexpected registration errors.
///
/// # Panics
///
/// Fails if a duplicate component, undeclared place or excessive group is accepted.
#[test]
fn script_names_and_mask_bounds() -> Result<(), Error> {
    let seats = ["FrontLeft".to_owned()];
    let mut parts = (1..=63).map(|i| format!("Part{i}")).collect::<Vec<_>>();
    parts.push("SeatFrontLeft".to_owned());
    let mut catalog = Catalog::new(&parts, &seats)?;
    assert_eq!(catalog.register("Empty", &[], &seats), Err(Error::Catalog));
    assert_eq!(
        catalog.register("Unknown", &["Engine".into()], &[]),
        Err(Error::Catalog)
    );
    assert_eq!(
        catalog.register("Base.Car", &parts, &seats),
        Err(Error::Catalog)
    );
    assert_eq!(
        catalog.register("Repeat", &["Part1".into(), "Part1".into()], &[]),
        Err(Error::Catalog)
    );
    catalog.register("Car", &parts, &seats)?;
    assert_eq!(catalog.register("Car", &[], &[]), Err(Error::Catalog));
    assert_eq!(catalog.models["Car"].parts, u64::MAX);
    parts.push("Extra".into());
    assert!(Catalog::new(&parts, &seats).is_err());
    assert!(Catalog::new(&["A".into(), "A".into()], &seats).is_err());
    Ok(())
}

/// Verifies shared model storage, finite positions and non-overwriting IDs.
///
/// # Errors
///
/// Propagates fixture or valid instance failures.
///
/// # Panics
///
/// Fails on acceptance of an invalid ID, duplicate, coordinate or unshared name.
#[test]
fn instances_share_models_and_validate_positions() -> Result<(), Error> {
    let mut vehicles = fleet()?;
    let position = [110.5, 120.5, 0.0];
    assert!(vehicles.is_empty());
    assert!(vehicles.restore(-1, "CarNormal", position).is_err());
    assert!(vehicles.restore(0, "carnormal", position).is_err());
    for bad in [
        [f32::NAN, 1.0, 0.0],
        [1.0, f32::INFINITY, 0.0],
        [65536.0, 1.0, 0.0],
        [1.0, 1.0, -33.0],
    ] {
        assert!(vehicles.restore(0, "CarNormal", bad).is_err());
    }
    vehicles.restore(0, "CarNormal", position)?;
    vehicles.restore(32766, "CarNormal", [2.0, 3.0, 0.0])?;
    assert_eq!(
        vehicles.restore(32767, "CarNormal", position),
        Err(Error::Instance)
    );
    assert!(vehicles.get(32767).is_none());
    assert!(vehicles.restore(0, "Trailer", position).is_err());
    let original = vehicles.get(0).unwrap();
    assert_eq!(original.model(), "CarNormal");
    assert_eq!(original.position(), position);
    assert!(Arc::ptr_eq(
        &original.model,
        &vehicles.get(32766).unwrap().model
    ));
    assert!(vehicles.get(-1).is_none());
    assert_eq!(original.parts.capacity() + original.seats.capacity(), 0);
    Ok(())
}

/// Prevents one account from occupying two seats, even across vehicle instances.
///
/// # Errors
///
/// Propagates valid component and occupant restores.
///
/// # Panics
///
/// Fails on cross-model parts, duplicate seats, invalid conditions or partial mutations.
#[test]
fn sparse_conditions_and_unique_passengers() -> Result<(), Error> {
    let mut vehicles = fleet()?;
    for (id, model) in [(0, "Trailer"), (1, "CarNormal"), (2, "CarNormal")] {
        vehicles.restore(id, model, [f32::from(id), 20.0, 0.0])?;
    }
    assert!(vehicles.set_condition(0, "Engine", 50).is_err());
    assert!(vehicles.set_condition(1, "Engine", 101).is_err());
    assert!(vehicles.set_condition(3, "Engine", 55).is_err());
    assert_eq!(vehicles.condition(1, "Engine"), None);
    vehicles.set_condition(1, "Engine", 0)?;
    vehicles.set_condition(2, "Engine", 100)?;
    assert!(vehicles.set_condition(1, "Engine", 1).is_err());
    assert_eq!(vehicles.condition(1, "Engine"), Some(0));
    assert!(vehicles.seat(0, "FrontLeft", PlayerId(1)).is_err());
    assert!(vehicles.seat(1, "FrontLeft", PlayerId(0)).is_err());
    vehicles.seat(1, "FrontLeft", PlayerId(1))?;
    assert!(vehicles.seat(1, "FrontLeft", PlayerId(2)).is_err());
    assert!(vehicles.seat(2, "FrontLeft", PlayerId(1)).is_err());
    vehicles.seat(2, "FrontLeft", PlayerId(2))?;
    assert_eq!(vehicles.occupant(1, "FrontLeft"), Some(PlayerId(1)));
    assert_eq!(vehicles.occupant(2, "FrontLeft"), Some(PlayerId(2)));
    Ok(())
}
