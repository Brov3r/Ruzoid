//! Tests clock and geometry constraints independently of delivery order.

use super::*;

/// Exercises repeated samples, immutable failed proposals and accumulated travel.
///
/// # Panics
///
/// Fails on a stale timestamp, drift at the exclusive bound, teleport or consumed rejection.
#[test]
fn shared_clock() {
    let parked = Drive::parked([1200.0, 3400.0], [0., 1.])
        .unwrap()
        .grant(1000);
    let at = [1200.25, 3400.0, 0.31];
    let level = [0., 0., 0., 1.];
    for invalid in [i64::MIN, 0, 2000, i64::MAX] {
        assert!(parked.propose(1000, invalid, at, level, 0.).is_none());
    }
    let next = parked.propose(1000, 1001, at, level, 18.).unwrap();
    assert!(!next.stopped());
    assert!(next.propose(1100, 1001, at, level, 18.).is_none());
    assert!(
        next.propose(1000, 1002, [1201., 3400., 0.31], level, 18.)
            .is_none()
    );
    assert!(
        next.propose(1100, 1002, [1201., 3400., 0.31], level, 18.)
            .is_some()
    );
    assert!(
        next.propose(1600, 1600, [1219., 3400., 0.31], level, 180.)
            .is_none()
    );
    assert_eq!(parked.position(), [1200., 3400.]);
}

/// Checks equivalent quaternion signs, excessive rotation, tilt and invalid components.
///
/// # Panics
///
/// Fails on a lost valid heading or accepted non-ground pose.
#[test]
fn ground_only() {
    let car = Drive::parked([100., 200.], [0., 1.]).unwrap().grant(1);
    let at = [100., 200., 0.3];
    assert!(car.propose(1, 1, at, [0., 0., 0., -1.], 0.).is_some());
    for rotation in [
        [0., 1., 0., 0.],
        [1., 0., 0., 0.],
        [0.; 4],
        [0., f32::NAN, 0., 1.],
    ] {
        assert!(car.propose(1, 1, at, rotation, 0.).is_none());
    }
    assert!(Drive::parked([f32::NAN, 1.], [0., 1.]).is_none());
    assert!(Drive::parked([10., 10.], [0., f32::NAN]).is_none());
    assert!(
        car.propose(1, 1, [100., 200., 2.], [0., 0., 0., 1.], 0.)
            .is_none()
    );
    assert!(
        car.propose(1, 1, at, [0., 0., 0., 1.], f32::INFINITY)
            .is_none()
    );
}
