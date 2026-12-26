//! Committed dynamic barriers independently of static floor and wall checks.

use super::*;
use rusqlite::Connection;

/// Returns the dynamic door restrictions on the given `edge` at `square`.
fn door(changes: &Changes, square: [i32; 3], edge: u8) -> Barriers {
    changes.barriers(
        square,
        Tile {
            door_west: edge & WEST != 0,
            door_north: edge & NORTH != 0,
            ..Tile::default()
        },
    )
}

/// Returns the dynamic window restrictions on the given `edge` at `square`.
fn window(changes: &Changes, square: [i32; 3], edge: u8) -> Barriers {
    changes.barriers(
        square,
        Tile {
            window_west: edge & WEST != 0,
            window_north: edge & NORTH != 0,
            ..Tile::default()
        },
    )
}

/// Confirms the distinct effects of window frames and each placed glass state.
///
/// # Panics
///
/// Fails if a frame allows walking or if a closed pane is ignored for reach.
#[test]
fn placed_windows() {
    let changes = Changes::default();
    for (host, edge, reach) in [
        ([772, 9775, -1], NORTH, NORTH),
        ([1349, 5903, 0], WEST, WEST),
        ([567, 9416, 0], NORTH, 0),
        ([406, 9649, 0], WEST, 0),
        ([1514, 5622, 2], WEST, WEST),
        ([96, 8948, 0], WEST | NORTH, WEST | NORTH),
        ([0, 0, 0], NORTH, 0),
    ] {
        assert_eq!(window(&changes, host, edge), Barriers { walk: edge, reach });
    }
}

/// Confirms that two distinct broken ordinals are needed at one stacked edge.
///
/// # Panics
///
/// Fails if either glass change clears the frame or the wrong pane.
#[test]
fn separate_panes() {
    let mut changes = Changes::default();
    let host = [1514, 5622, 2];
    let square = Square {
        x: 1514,
        y: 5622,
        z: 2,
    };
    changes.broken.insert((square, 1));
    assert_eq!(window(&changes, host, WEST).reach, WEST);
    changes.broken.insert((square, 2));
    assert_eq!(
        window(&changes, host, WEST),
        Barriers {
            walk: WEST,
            reach: 0
        }
    );
}

/// Restores explicit doors, ordinary doors and panes across signed levels.
///
/// # Errors
///
/// Propagates schema, setup and restore errors from the private memory database.
///
/// # Panics
///
/// Fails on an ignored save, an invented authority or a leak across resets.
#[test]
fn restored_overrides() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let base = Changes::load(&db, 17)?;
    db.execute_batch(
        "INSERT INTO door_states VALUES(17,10768,10267,3,1,0,0,-1),
                                      (17,10771,10269,3,0,1,1,42);
         INSERT INTO map_door_changes VALUES(17,435,9837,-1,3,1,1),
                                              (17,45,9430,1,5,1,1),
                                              (17,387,9631,0,1,0,1);
         INSERT INTO window_controls VALUES(17,10720,10630,3,1,50,0,0,0,0,1,0,0,8);
         INSERT INTO smashed_windows(reset_id,x,y,glass_x,glass_y) VALUES(17,6657,5265,6657,5264);",
    )?;
    let restored = Changes::load(&db, 17)?;
    let fresh = Changes::load(&db, 18)?;
    let closed = Barriers {
        walk: NORTH,
        reach: NORTH,
    };
    for host in [[10768, 10267, 0], [435, 9837, -1], [45, 9430, 1]] {
        assert_eq!(door(&base, host, NORTH), closed);
        assert_eq!(door(&restored, host, NORTH), Barriers::default());
        assert_eq!(door(&fresh, host, NORTH), closed);
    }
    assert_eq!(door(&restored, [10771, 10269, 0], NORTH), closed);
    assert_eq!(door(&base, [387, 9631, 0], NORTH), Barriers::default());
    assert_eq!(door(&restored, [387, 9631, 0], NORTH), closed);
    for (host, edge) in [([10720, 10630, 0], WEST), ([6657, 5265, 0], NORTH)] {
        assert_eq!(window(&base, host, edge).reach, edge);
        assert_eq!(
            window(&restored, host, edge),
            Barriers {
                walk: edge,
                reach: 0
            }
        );
        assert_eq!(window(&fresh, host, edge).reach, edge);
    }
    Ok(())
}

/// Restores all four sections of a garage and all leaves of a swinging pair.
///
/// # Errors
///
/// Propagates memory database setup and load failures.
///
/// # Panics
///
/// Fails on a stale non-root edge, an extra perpendicular edge or a
/// different result across the garage's chunk boundary.
#[test]
fn shared_assembly_state() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let base = Changes::load(&db, 17)?;
    db.execute_batch(
        "INSERT INTO map_group_changes VALUES(17,415,9691,0,2,1,1),
                                              (17,729,12145,0,1,1,1);",
    )?;
    let opened = Changes::load(&db, 17)?;
    db.execute_batch("UPDATE map_group_changes SET open=0,revision=2")?;
    let shut = Changes::load(&db, 17)?;
    let closed = Barriers {
        walk: NORTH,
        reach: NORTH,
    };
    for (left, y) in [(415, 9691), (729, 12145)] {
        for x in left..left + 4 {
            let host = [x, y, 0];
            assert_eq!(door(&base, host, NORTH), closed);
            assert_eq!(door(&opened, host, NORTH), Barriers::default());
            assert_eq!(door(&shut, host, NORTH), closed);
        }
    }
    assert_eq!(door(&base, [64, 9433, 0], NORTH), Barriers::default());
    assert_eq!(
        door(&opened, [729, 12145, 0], NORTH | WEST),
        Barriers {
            walk: WEST,
            reach: WEST
        }
    );
    assert_eq!(
        opened.barriers([729, 12146, 0], Tile::default()),
        Barriers::default()
    );
    Ok(())
}

/// A saved door frees a real map edge only for the matching reset.
///
/// # Errors
///
/// Propagates schema, door revision and world restoration failures.
///
/// # Panics
///
/// Fails if static collision or the wrong reset overrides the edge state.
#[test]
fn restored_door_walk_and_reach() -> anyhow::Result<()> {
    use crate::udp::replication::Hub;
    use world::simulation::SessionId;
    let db = Connection::open_in_memory()?;
    let mut hub = Hub {
        windows: Changes::load(&db, 17)?,
        ..Hub::default()
    };
    db.execute_batch(
        "INSERT INTO door_states VALUES(17,10768,10267,3,1,0,0,-1);
         INSERT INTO map_group_changes VALUES(17,415,9691,0,2,1,1),
                                              (17,729,12145,0,1,1,1);",
    )?;
    for (reset, open) in [(17, true), (18, false)] {
        hub.windows = Changes::load(&db, reset)?;
        hub.windows.mapped = true;
        for [x, y] in [[10768.5, 10267.5], [416.5, 9691.5], [730.5, 12145.5]] {
            let from = [x, y, 0.];
            let to = [x, y - 1., 0.];
            for (a, b) in [(from, to), (to, from)] {
                assert_eq!(
                    hub.clear_step(SessionId(1), a, b),
                    open,
                    "walk {a:?} to {b:?}"
                );
                assert_eq!(hub.windows.clear_reach(a, b), open, "reach {a:?} to {b:?}");
            }
        }
    }
    Ok(())
}
