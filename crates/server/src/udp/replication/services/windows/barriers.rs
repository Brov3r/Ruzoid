//! Committed door and pane restrictions for ordinary movement and reach.

use super::{Changes, Object, Square};
use world::geometry::{
    closed_windows,
    collision::{Barriers, NORTH, WEST},
    door_obstacle,
    terrain::Tile,
};

/// Combines the independent `west` and `north` terrain indicators.
fn edges(west: bool, north: bool) -> u8 {
    (u8::from(west) * WEST) | (u8::from(north) * NORTH)
}

/// Read-only dynamic collision queries, independent of viewer knowledge.
impl Changes {
    /// Returns the edge freed by a confirmed open door at `square`, or zero.
    ///
    /// A garage or a moving pair shares a single durable owner. Its open
    /// sprite does not introduce a second perpendicular collision plane.
    fn open_door_edge(&self, square: [i32; 3]) -> u8 {
        let Some(door) = door_obstacle(square) else {
            return 0;
        };
        let [x, y, z] = door.owner;
        let Ok(z) = i8::try_from(z) else {
            return 0;
        };
        let object = Object {
            square: Square { x, y, z },
            index: door.index,
        };
        if self
            .doors
            .committed_open(object)
            .unwrap_or(door.initially_open)
        {
            edges(!door.north, door.north)
        } else {
            0
        }
    }

    /// Returns the dynamic barriers on the west and north edges of `square`.
    ///
    /// The caller supplies the corresponding terrain `tile` and checks walls,
    /// floors and separate action constraints. No queued report grants access.
    pub(in crate::udp::replication) fn barriers(&self, square: [i32; 3], tile: Tile) -> Barriers {
        let mut doors = edges(tile.door_west, tile.door_north);
        let frames = edges(tile.window_west, tile.window_north);
        if doors != 0 {
            doors &= !self.open_door_edge(square);
        }
        let panes = if frames == 0 {
            0
        } else {
            let [x, y, z] = square;
            match i8::try_from(z) {
                Ok(z) => {
                    let host = Square { x, y, z };
                    frames
                        & closed_windows(square, |index| {
                            self.broken.contains(&(host, index))
                                || self.openings.is_open(host, index)
                        })
                }
                Err(_) => frames,
            }
        };
        Barriers {
            walk: doors | frames,
            reach: doors | panes,
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/udp/replication/services/windows/barriers.rs"]
mod tests;
