//! Ground footprint, displacement, obstruction and rotational sweep checks.

use super::*;
use crate::vehicles::{Catalog, Wreck};
use std::sync::Arc;

/// Returns a north-south or rotated sedan at `x` and `y`, using yaw `radians`.
///
/// # Panics
///
/// Fails if the fixture is outside the ground or has an invalid heading.
fn car(x: f32, y: f32, radians: f32) -> CarNormal {
    let (a, b) = (radians * 0.5).sin_cos();
    CarNormal::new([x, y, 0.], [0., a, 0., b]).unwrap()
}

/// A clear ground square for synthetic trajectory checks.
fn road() -> Surface {
    let mut surface = Surface::default();
    surface.tile.floor = true;
    surface
}

/// Tests exact intersection of walking segments and the movable garage margin.
///
/// # Panics
///
/// Fails on tunneling, upper-floor collisions, an obstructed door exit or
/// a path through the opposite side of a car that overlaps the actor.
#[test]
fn foot_segments_and_garage_clearance() {
    let car = car(100., 100., 0.);
    let shape = Body::sedan(car);
    for z in [0., 0.9] {
        assert!(shape.blocks_step([97., 100., z], [103., 100., z], false));
        assert!(!shape.blocks_step([97., 103., z], [103., 103., z], false));
    }
    let fleet = Fleet::default();
    assert!(!fleet.blocks_step(Some(car), [97., 100., 1.], [103., 100., 1.]));
    assert!(!fleet.blocks_step(Some(car), [97., 100., -1.], [103., 100., -1.]));
    assert!(fleet.blocks_step(Some(car), [100., 101., -1.], [100., 100., 0.]));
    assert!(!fleet.blocks_step(Some(car), [100., 100., -1.], [102., 100., 0.]));
    assert!(!fleet.blocks_step(Some(car), [100., 100., 0.], [100., 100., 0.]));
    assert!(shape.blocks_step([100.4, 100., 0.], [97., 100., 0.], false));
    assert!(!shape.blocks_step([100.4, 100., 0.], [103., 100., 0.], false));
    assert!(shape.blocks_step([101., 100., 0.], [100.75, 100., 0.], false));
    assert!(!shape.blocks_step([101., 100., 0.], [100.75, 100., 0.], true));
    assert!(fleet.blocks_step(Some(car), [f32::NAN, 100., 0.], [102., 100., 0.]));
    assert!(fleet.blocks_step(None, [100., 100., 0.], [125., 125., 0.]));
    for i in 0..4 {
        let seat = car.seat(i).unwrap();
        assert!(!shape.blocks_step(seat.exit, seat.outside, false));
    }
}

/// Resolves active vehicle orientation consistently with front and rear interaction areas.
///
/// # Panics
///
/// Fails if yaw is ignored or either panel projects to the wrong end.
#[test]
fn heading_and_panels() {
    let vertical = car(100., 100., 0.);
    let horizontal = car(100., 100., std::f32::consts::FRAC_PI_2);
    let crossing =
        |sedan| Fleet::default().blocks_step(Some(sedan), [101.6, 98., 0.], [101.6, 102., 0.]);
    assert!(!crossing(vertical));
    assert!(crossing(horizontal));
    for front in [true, false] {
        let point = horizontal.panel_center(front);
        assert_eq!(point[0] > 100., front);
        assert!(horizontal.at_panel(front, point));
        assert!(!horizontal.at_panel(!front, point));
    }
}

/// Rejects paths through each registered wreck, including across chunk boundaries.
///
/// # Panics
///
/// Fails if registration, the spatial index or the ground check misses a body.
#[test]
fn restored_wrecks_are_ground_obstacles() {
    for model in [
        "SUVBurnt",
        "CarNormalBurnt",
        "PickUpVanBurnt",
        "PickupSpecialBurnt",
    ] {
        let mut catalog = Catalog::new(&["SeatFrontLeft".into()], &["FrontLeft".into()]).unwrap();
        catalog.register(model, &[], &[]).unwrap();
        let mut fleet = Fleet::new(Arc::new(catalog));
        fleet.restore(12, model, [104., 100., 0.]).unwrap();
        fleet
            .restore_wreck(
                12,
                Wreck {
                    rotation: [0., 1.],
                    color: [0.; 3],
                    key_id: 1,
                    mechanical_id: 1,
                },
            )
            .unwrap();
        assert!(fleet.blocks_step(None, [100., 100., 0.], [108., 100., 0.]));
        assert!(!fleet.blocks_step(None, [100., 100., 1.], [108., 100., 1.]));
        for (y, blocked) in [(100., true), (106., false)] {
            assert_eq!(
                fleet.blocks_drive(car(100., y, 0.), car(108., y, 0.), |_| Some(road())),
                blocked
            );
        }
    }
}

/// Tests every supported map obstruction, including an independently changing door.
///
/// # Panics
///
/// Fails if only the final footprint is checked or an open gate blocks travel.
#[test]
fn swept_map_edges_and_full_tiles() {
    let fleet = Fleet::default();
    let blocked = |north: bool, obstacle| {
        let (from, to) = if north {
            (car(104.5, 96., 0.), car(104.5, 104., 0.))
        } else {
            (car(100., 100.5, 0.), car(108., 100.5, 0.))
        };
        fleet.blocks_drive(from, to, |square| {
            if square == [104, 100, 0] {
                obstacle
            } else {
                Some(road())
            }
        })
    };
    assert!(!blocked(false, Some(road())));
    assert!(blocked(false, None));
    assert!(blocked(false, Some(Surface::default())));
    for change in [
        |s: &mut Surface| s.tile.water = true,
        |s: &mut Surface| s.tile.solid = true,
        |s: &mut Surface| s.tile.solid_trans = true,
        |s: &mut Surface| s.tile.tree = true,
        |s: &mut Surface| {
            s.tile.stairs = Some(terrain::Stairs {
                north: true,
                step: 1,
            })
        },
        |s: &mut Surface| s.tile.window_west = true,
        |s: &mut Surface| s.tile.hoppable_west = true,
        |s: &mut Surface| s.tile.west = true,
    ] {
        let mut obstruction = road();
        change(&mut obstruction);
        assert!(blocked(false, Some(obstruction)));
    }
    for north in [true, false] {
        let mut doorway = road();
        doorway.tile.door_north = north;
        doorway.tile.door_west = !north;
        assert!(!blocked(north, Some(doorway)));
        doorway.barriers.walk = if north { NORTH } else { WEST };
        assert!(blocked(north, Some(doorway)));
    }
    let mut obstruction = road();
    obstruction.tile.north = true;
    assert!(blocked(true, Some(obstruction)));
    obstruction.tile.north = false;
    obstruction.tile.window_north = true;
    assert!(blocked(true, Some(obstruction)));
    obstruction.tile.window_north = false;
    obstruction.tile.hoppable_north = true;
    assert!(blocked(true, Some(obstruction)));
}

/// Distinguishes a clipped corner during a turn from a nearby parallel pass.
///
/// # Panics
///
/// Fails when a rotation-only contact goes undetected or a clear turn is rejected.
#[test]
fn rotating_corner_sweep() {
    let fleet = Fleet::default();
    let from = car(100., 100., 0.);
    let to = car(100., 100., std::f32::consts::FRAC_PI_2);
    for (point, blocked) in [([101, 101, 0], true), ([102, 102, 0], false)] {
        assert_eq!(
            fleet.blocks_drive(from, to, |square| {
                let mut s = road();
                s.tile.solid = square == point;
                Some(s)
            }),
            blocked
        );
    }
}

/// A pre-existing overlap allows retreat without a diagonal shortcut through the wall.
///
/// # Panics
///
/// Fails on admitting a deeper penetration or trapping a stationary car.
#[test]
fn retreat_from_old_overlap() {
    let blocked = |x, y| {
        Fleet::default().blocks_drive(car(100.5, 100., 0.), car(x, y, 0.), |square| {
            let mut s = road();
            s.tile.west = square == [100, 99, 0];
            Some(s)
        })
    };
    assert!(!blocked(101.5, 100.));
    assert!(!blocked(100.5, 100.));
    assert!(blocked(99.5, 102.));
}
