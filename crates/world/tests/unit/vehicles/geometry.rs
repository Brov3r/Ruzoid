//! Independent Build 42.23.0 sedan placement and door access checks.

use super::*;

/// Compares `point` to an independent `expected` floor-zero XY pair in tiles.
///
/// # Panics
///
/// Fails on nonfinite data, the wrong floor or error above 0.00002 tiles.
fn close(point: [f32; 3], expected: [f32; 2]) {
    let [x, y, z] = point;
    let [u, v] = expected;
    assert!(
        (x - u).abs() < 0.000_02 && (y - v).abs() < 0.000_02 && z == 0.0,
        "{point:?} vs {expected:?}"
    );
}

/// Checks script declaration order, door names, direction and all movement links.
///
/// # Panics
///
/// Fails if a seat changes sides, a point moves to the wrong row, a
/// script part does not bind or an unsupported transition becomes available.
#[test]
fn passenger_roles_and_door_sides() {
    let car = CarNormal::new([10.0, 10.0, 0.0], [0.0, 0.0, 0.0, 1.0]).unwrap();
    let cases = [
        (
            0,
            "FrontLeft",
            [10.319_956, 10.159_978],
            [11.130_038, 10.220_038],
            [10.981_981, 10.220_038],
        ),
        (
            1,
            "FrontRight",
            [9.680_044, 10.159_978],
            [8.869_962, 10.220_038],
            [9.018_019, 10.220_038],
        ),
        (
            2,
            "RearLeft",
            [10.319_956, 9.409_956],
            [11.130_038, 9.389_936],
            [10.981_981, 9.389_936],
        ),
        (
            3,
            "RearRight",
            [9.680_044, 9.409_956],
            [8.869_962, 9.389_936],
            [9.018_019, 9.389_936],
        ),
    ];
    for (ordinal, name, inside, outside, exit) in cases {
        let seat = car.seat(ordinal).unwrap();
        assert_eq!(seat.name, name);
        assert_eq!(seat.part, format!("Seat{name}"));
        assert_eq!(seat.door, format!("Door{name}"));
        close(seat.inside, inside);
        close(seat.outside, outside);
        close(seat.exit, exit);
        assert!(car.contains(seat.inside));
        assert!(!car.in_area(ordinal, seat.inside));
        for point in [seat.center, seat.outside, seat.exit] {
            assert!(car.in_area(ordinal, point));
            assert!(!car.contains(point));
            assert!(!car.in_area(ordinal ^ 1, point));
            assert!(!car.in_area(ordinal ^ 2, point));
        }
    }
    for from in [0, 1, 2, 3, 4, 5, u8::MAX] {
        assert_eq!(car.seat(from).is_some(), from < 4);
        for to in [0, 1, 2, 3, 4, 5, u8::MAX] {
            assert_eq!(
                CarNormal::can_switch(from, to),
                from < 4 && to < 4 && from != to
            );
        }
    }
    // A small overlap between the two areas on each side must not select a seat implicitly.
    let overlap = [11.24, 9.805, 0.0];
    assert!(car.in_area(0, overlap) && car.in_area(2, overlap));
    assert!(!car.in_area(4, overlap));
    assert!(car.in_area(0, [10.811, 10.22, 0.0]));
    assert!(!car.in_area(0, [10.809, 10.22, 0.0]));
    assert!(car.in_area(0, [11.669, 10.22, 0.0]));
    assert!(!car.in_area(0, [11.671, 10.22, 0.0]));
    assert!(car.contains([10.8, 12.37, 0.0]));
    assert!(!car.contains([10.8, 12.371, 0.0]));
}

/// Resolves a non-cardinal pose and its equivalent negated quaternion.
///
/// # Panics
///
/// Fails if axis order, sign, inverse projection or normalization is incorrect.
#[test]
fn oblique_rotation_uses_physics_axes() {
    for rotation in [
        [0.0, 0.6, 0.0, 0.8],
        [0.0, -0.6, 0.0, -0.8],
        [0.0, 0.600_001, 0.0, 0.800_001],
    ] {
        let car = CarNormal::new([20.0, 30.0, 0.0], rotation).unwrap();
        let driver = car.seat(0).unwrap();
        let rear = car.seat(3).unwrap();
        close(driver.inside, [20.243_166, 29.737_637]);
        close(driver.exit, [20.486_19, 29.118_91]);
        close(rear.inside, [19.343_97, 30.141_945]);
        close(rear.outside, [19.097_929, 30.914_019]);
        assert!(car.in_area(0, driver.exit) && car.in_area(3, rear.outside));
        assert!(!car.in_area(3, driver.exit));
        assert!(car.contains(driver.inside) && !car.contains(driver.exit));
    }
}

/// Verifies the independently inspected road bounds and driver approach in Muldraugh.
///
/// # Panics
///
/// Fails if any body corner leaves the two bare pavement rows, any
/// door leaves the four checked rows or the driver faces away from the house.
#[test]
fn muldraugh_road_fits_car_and_doors() {
    let car = CarNormal::new(MULDRAUGH_POSITION, MULDRAUGH_ROTATION).unwrap();
    assert_eq!(car.forward, [-1.0, 0.0]);
    for left in [-HALF_WIDTH, HALF_WIDTH] {
        for forward in [-HALF_LENGTH, HALF_LENGTH] {
            let [x, y, z] = car.project(left, forward);
            assert!((10770.0..10779.0).contains(&x));
            assert!((10261.0..10263.0).contains(&y));
            assert_eq!(z, 0.0);
        }
    }
    for i in 0..4 {
        let seat = car.seat(i).unwrap();
        let [cx, cy, _] = seat.center;
        for sign in [-1.0, 1.0] {
            assert!((10770.0..10779.0).contains(&(cx + sign * HALF_AREA)));
            assert!((10260.0..10264.0).contains(&(cy + sign * HALF_AREA)));
        }
        for point in [seat.inside, seat.exit, seat.outside] {
            let [x, y, z] = point;
            assert!((10770.0..10779.0).contains(&x));
            assert!((10260.0..10264.0).contains(&y));
            assert_eq!(z, 0.0);
        }
        assert!(car.in_area(i, seat.exit) && !car.contains(seat.exit));
    }
    let driver = car.seat(0).unwrap();
    assert_eq!(driver.exit.map(f32::floor), [10774.0, 10263.0, 0.0]);
    assert_eq!(driver.inside.map(f32::floor), [10774.0, 10262.0, 0.0]);
    for x in 10770..=10778 {
        for y in 10260..=10263 {
            let square = [x, y, 0];
            assert!(!crate::storage::occupied(square));
            assert!(!crate::geometry::ordinary_door(square, 2));
            assert!(!crate::geometry::ordinary_door(square, 3));
        }
    }
}

/// Rejects invalid world extents, malformed rotations and off-floor access.
///
/// # Panics
///
/// Fails if a non-ground pose or a nonfinite, tilted or oversized input passes.
#[test]
fn pose_and_actor_bounds() {
    for position in [
        [0.5, 30.0, 0.0],
        [20.0, 65535.0, 0.0],
        [20.0, 30.0, 1.0],
        [20.0, 30.0, -1.0],
        [20.0, 30.0, 0.01],
        [f32::NAN, 30.0, 0.0],
        [20.0, f32::INFINITY, 0.0],
    ] {
        assert!(CarNormal::new(position, MULDRAUGH_ROTATION).is_none());
    }
    for rotation in [
        [0.0; 4],
        [0.0, 0.0, 0.0, 0.999_99],
        [0.0, 0.0, 0.0, 1.000_01],
        [0.000_001, 0.0, 0.0, 1.0],
        [0.0, 0.0, 0.000_001, 1.0],
        [0.0, f32::NAN, 0.0, 0.0],
        [0.0, 0.0, 0.0, f32::INFINITY],
    ] {
        assert!(CarNormal::new(MULDRAUGH_POSITION, rotation).is_none());
    }
    let car = CarNormal::new(MULDRAUGH_POSITION, MULDRAUGH_ROTATION).unwrap();
    let seat = car.seat(0).unwrap();
    for z in [1.0, -0.01, f32::NAN, f32::INFINITY] {
        let [x, y, _] = seat.exit;
        assert!(!car.in_area(0, [x, y, z]));
        let [x, y, _] = seat.inside;
        assert!(!car.contains([x, y, z]));
    }
    assert!(!car.in_area(0, [f32::NAN, seat.center[1], 0.0]));
    assert!(!car.contains([seat.inside[0], f32::NEG_INFINITY, 0.0]));
}

/// Checks the default pose, alternate sites and rejection of invalid search origins.
///
/// # Panics
///
/// Fails on an out-of-range match, an unchecked floor or a displaced default car.
#[test]
fn appropriate_road_site() {
    assert_eq!(
        parking_near([10770, 10271, 0]),
        Some([10774.5, 10262.125, 0.])
    );
    assert_eq!(parking_near([1299, 7382, 0]), Some([1299.5, 7382.125, 0.]));
    for point in [
        [1299, 7382, -1],
        [1299, 7382, 1],
        [0, 0, 0],
        [i32::MIN, 7382, 0],
        [65536, 0, 0],
    ] {
        assert!(parking_near(point).is_none());
    }
}
