//! Public world invariants independent of networking and tick scheduling.

use std::time::Duration;
use world::simulation::{AdmissionError, Player, PlayerId, SessionId, Simulation};

/// Returns a primary character bound to connection `generation`.
fn player(generation: u64) -> Player {
    Player {
        session: SessionId(generation),
        position: [10.5, 15.5, 0.0],
        width: 13,
    }
}

/// Late teardown cannot retire a replacement session or release its slot.
///
/// # Errors
///
/// Propagates an unexpected rejection during an initial or repeat admission.
///
/// # Panics
///
/// Fails if a stale generation removes a player or capacity changes on a rejection.
#[test]
fn reconnect_preserves_exclusive_ownership() -> Result<(), AdmissionError> {
    let mut world = Simulation::new(1);
    let id = PlayerId(4);
    world.enter(id, player(1))?;
    assert!(world.leave(id, SessionId(1)));
    world.enter(id, player(2))?;
    assert!(!world.leave(id, SessionId(1)));
    assert_eq!(world.enter(id, player(3)), Err(AdmissionError::Duplicate));
    assert_eq!(
        world.enter(PlayerId(5), player(4)),
        Err(AdmissionError::Full)
    );
    assert!(world.leave(id, SessionId(2)));
    world.enter(PlayerId(5), player(4))?;
    Ok(())
}

/// Invalid saved state must leave the entire capacity available.
///
/// # Errors
///
/// Propagates an unexpected rejection of a valid boundary position.
///
/// # Panics
///
/// Fails if coordinates or view sizes outside the supported ranges are admitted.
#[test]
fn invalid_state_never_reserves_a_slot() -> Result<(), AdmissionError> {
    let mut world = Simulation::new(1);
    let id = PlayerId(9);
    for (position, width) in [
        ([f32::NAN, 1.0, 0.0], 13),
        ([1.0, f32::INFINITY, 0.0], 13),
        ([65536.0, 0.0, 0.0], 13),
        ([0.0, -1.0, 0.0], 13),
        ([0.0, 0.0, 32.0], 13),
        ([0.0, 0.0, -33.0], 13),
        ([0.0; 3], 11),
        ([0.0; 3], 21),
    ] {
        assert_eq!(
            world.enter(
                id,
                Player {
                    position,
                    width,
                    ..player(1)
                }
            ),
            Err(AdmissionError::Invalid)
        );
    }
    world.enter(
        id,
        Player {
            position: [0.0, 0.0, -32.0],
            width: 20,
            ..player(1)
        },
    )
}

/// The clock counts populated time once regardless of the number of characters.
///
/// # Errors
///
/// Propagates unexpected admission failures.
///
/// # Panics
///
/// Fails on double counting, wraparound or advancing an idle world.
#[test]
fn clock_tracks_active_time() -> Result<(), AdmissionError> {
    let mut world = Simulation::new(2);
    world.advance(Duration::from_secs(10));
    world.enter(PlayerId(7), player(10))?;
    world.enter(PlayerId(8), player(11))?;
    world.advance(Duration::from_millis(55));
    assert_eq!(world.elapsed(), Duration::from_millis(55));
    world.advance(Duration::MAX);
    assert_eq!(world.elapsed(), Duration::MAX);
    Ok(())
}

/// Authoritative coordinates are visible and mutable only for their current generation.
///
/// # Errors
///
/// Propagates an unexpected admission failure.
///
/// # Panics
///
/// Fails on stale movement, a repeated position counted as a change or a leaked snapshot.
#[test]
fn position_follows_the_live_session() -> Result<(), AdmissionError> {
    let mut world = Simulation::new(1);
    let id = PlayerId(81);
    let first = player(1);
    let second = player(2);
    let next = [11.0, 15.5, 0.0];
    assert_eq!(world.position(id, first.session), None);
    assert!(!world.update_position(id, first.session, next));
    world.enter(id, first)?;
    assert_eq!(world.position(id, first.session), Some(first.position));
    assert!(!world.update_position(id, first.session, first.position));
    assert!(world.update_position(id, first.session, next));
    assert_eq!(world.position(id, first.session), Some(next));
    assert!(world.leave(id, first.session));
    assert_eq!(world.position(id, first.session), None);
    world.enter(id, second)?;
    assert_eq!(world.position(id, first.session), None);
    assert!(!world.update_position(id, first.session, next));
    assert_eq!(world.position(id, second.session), Some(second.position));
    Ok(())
}

/// A report cannot move an admitted character outside the supported save bounds.
///
/// # Errors
///
/// Propagates rejection of a valid initial position.
///
/// # Panics
///
/// Fails if a malformed or out-of-world report replaces the saved position.
#[test]
fn movement_rejects_invalid_coordinates() -> Result<(), AdmissionError> {
    let mut world = Simulation::new(1);
    let id = PlayerId(1);
    let start = Player {
        position: [0.0, 65535.5, 31.0],
        ..player(1)
    };
    world.enter(id, start)?;
    for position in [
        [f32::NAN, 65535.5, 31.0],
        [0.0, f32::INFINITY, 31.0],
        [0.0, 65535.5, f32::NAN],
        [-0.5, 65535.5, 31.0],
        [0.0, 65536.0, 31.0],
        [0.0, 65535.5, 31.5],
    ] {
        assert!(!world.update_position(id, start.session, position));
    }
    assert_eq!(world.position(id, start.session), Some(start.position));
    Ok(())
}

/// Backtracking and short reports share one distance budget on the active clock.
///
/// # Errors
///
/// Propagates unexpected admission failures.
///
/// # Panics
///
/// Fails if report count, direction or another player's movement changes available travel.
#[test]
fn movement_spends_distance_once_per_session() -> Result<(), AdmissionError> {
    let mut world = Simulation::new(2);
    let id = PlayerId(1);
    let session = SessionId(1);
    world.enter(id, player(1))?;
    world.enter(PlayerId(2), player(2))?;
    assert!(!world.update_position(id, session, [13.5, 16.5, 0.0]));
    for x in [11.5, 10.5, 11.5] {
        assert!(world.update_position(id, session, [x, 15.5, 0.0]));
    }
    assert!(!world.update_position(id, session, [11.75, 15.5, 0.0]));
    assert!(world.update_position(PlayerId(2), SessionId(2), [13.5, 15.5, 0.0]));
    world.advance(Duration::from_millis(100));
    assert!(!world.update_position(id, session, [13.0, 16.0, 0.0]));
    assert!(world.update_position(id, session, [13.0, 15.5, 0.0]));
    assert!(!world.update_position(id, session, [13.25, 15.5, 0.0]));
    Ok(())
}

/// Idle time accrues bounded travel only for characters already in the world.
///
/// # Errors
///
/// Propagates unexpected admission failures.
///
/// # Panics
///
/// Fails on a teleport, retained overflow credit or an inherited idle allowance.
#[test]
fn idle_movement_credit_is_capped() -> Result<(), AdmissionError> {
    let mut world = Simulation::new(2);
    let id = PlayerId(1);
    let session = SessionId(1);
    world.enter(id, player(1))?;
    world.advance(Duration::from_secs(3600));
    world.enter(PlayerId(2), player(2))?;
    assert!(!world.update_position(PlayerId(2), SessionId(2), [14.5, 15.5, 0.0]));
    assert!(!world.update_position(id, session, [40.75, 15.5, 0.0]));
    assert!(world.update_position(id, session, [40.5, 15.5, 0.0]));
    assert!(!world.update_position(id, session, [40.75, 15.5, 0.0]));
    Ok(())
}

/// Floor changes have a separate allowance that also covers fractional stair movement.
///
/// # Errors
///
/// Propagates unexpected admission failures.
///
/// # Panics
///
/// Fails if repeated reports bypass the vertical speed or one-floor burst limit.
#[test]
fn vertical_movement_cannot_skip_floors() -> Result<(), AdmissionError> {
    let mut world = Simulation::new(1);
    let id = PlayerId(1);
    let session = SessionId(1);
    world.enter(id, player(1))?;
    world.advance(Duration::from_secs(10));
    assert!(!world.update_position(id, session, [10.5, 15.5, 2.0]));
    assert!(world.update_position(id, session, [10.5, 15.5, 0.5]));
    assert!(world.update_position(id, session, [10.5, 15.5, 1.0]));
    assert!(!world.update_position(id, session, [10.5, 15.5, 0.5]));
    world.advance(Duration::from_millis(250));
    assert!(!world.update_position(id, session, [10.5, 15.5, 0.0]));
    assert!(world.update_position(id, session, [10.5, 15.5, 0.5]));
    Ok(())
}

/// Invalid, oversized and stale samples never consult collision state.
///
/// # Errors
///
/// Propagates an unexpected admission failure.
///
/// # Panics
///
/// Fails on an unauthorized query or if a rejected step changes either allowance.
#[test]
fn collision_only_after_session_and_credit_checks() -> Result<(), AdmissionError> {
    let mut world = Simulation::new(1);
    let id = PlayerId(4);
    let session = SessionId(1);
    world.enter(id, player(1))?;
    let start = player(1).position;
    let end = [12.5, 15.5, 1.];
    for (generation, position) in [
        (2, end),
        (1, start),
        (1, [13.5, 15.5, 1.]),
        (1, [f32::NAN, 0., 0.]),
    ] {
        assert!(!world.update_position_if(id, SessionId(generation), position, |_, _| panic!()));
    }
    let mut calls = 0;
    for clear in [false, false, true] {
        assert_eq!(
            world.update_position_if(id, session, end, |old, next| {
                calls += 1;
                assert_eq!(old, start);
                assert_eq!(next, end);
                clear
            }),
            clear
        );
    }
    assert_eq!(calls, 3);
    assert_eq!(world.position(id, session), Some(end));
    assert!(!world.update_position_if(id, session, start, |_, _| panic!()));
    Ok(())
}
