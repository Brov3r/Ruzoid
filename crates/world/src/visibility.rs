//! Directed player visibility on accepted world positions.
//!
//! The simulation owner indexes each admitted session and removes it on departure.
//! Each observer has an independent square of interest. Ruzoid uses accepted
//! positions on both sides, excluding untrusted movement predictions. Changes describe only
//! transitions across its boundary. Use [Index::observers] to distribute motion
//! and periodic snapshots while a subject remains visible. Use [Index::observers_at]
//! for changes at a tile independent of the session that caused them.
//!
//! # Examples
//!
//! ```
//! use world::{simulation::SessionId, visibility::{Change, Index}};
//! let mut index = Index::default();
//! let observer = SessionId(1);
//! let subject = SessionId(2);
//! index.upsert(observer, [100.0, 100.0, 0.0], 20);
//! let changes = index.upsert(subject, [180.0, 100.0, 1.0], 12);
//! assert_eq!(changes, [Change { observer, subject, visible: true }]);
//! assert!(index.visible(observer, subject));
//! assert!(!index.visible(subject, observer));
//! assert_eq!(index.observers(subject).next(), Some(observer));
//! assert_eq!(index.remove(subject), [Change { observer, subject, visible: false }]);
//! ```

use crate::simulation::SessionId;
use std::collections::HashMap;

/// One directed transition for two distinct sessions. See the [module example](crate::visibility).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// Session whose view changed.
    pub observer: SessionId,
    /// Session that crossed the boundary of the observer's view.
    pub subject: SessionId,
    /// True on entry and false on leaving range or removal from the index.
    pub visible: bool,
}

/// A cell spans more tiles than the largest supported view radius of 96.
const CELL_SIDE: f32 = 128.0;

/// Validated horizontal position and effective viewing distance.
#[derive(Clone, Copy, PartialEq)]
struct View {
    /// Authoritative tile coordinates in the horizontal plane.
    xy: [f32; 2],
    /// Maximum absolute separation on each axis, in tiles.
    radius: f32,
}

/// Geometry shared by direct queries and transition detection.
impl View {
    /// Converts the accepted XYZ `position` and grid `width` in chunks to a view.
    ///
    /// Returns `None` outside the simulation's coordinate, floor or grid bounds.
    fn new([x, y, z]: [f32; 3], width: u8) -> Option<Self> {
        if !(0.0..65536.0).contains(&x)
            || !(0.0..65536.0).contains(&y)
            || !(-32.0..=31.0).contains(&z)
            || !(12..=20).contains(&width)
        {
            return None;
        }
        Some(Self {
            xy: [x, y],
            radius: f32::from(width / 2 + 2) * 8.0,
        })
    }

    /// Returns whether `other` lies inside this view, including its boundary.
    fn sees(self, other: Self) -> bool {
        let [x, y] = self.xy;
        let [u, v] = other.xy;
        (x - u).abs() <= self.radius && (y - v).abs() <= self.radius
    }

    /// Returns exactly integral cell coordinates, normalizing negative zero for hashing.
    fn cell(self) -> [f32; 2] {
        self.xy.map(|value| (value / CELL_SIDE).floor().abs())
    }
}

/// Yields the nine cell coordinates around and including the cell at `[x, y]`.
fn neighborhood([x, y]: [f32; 2]) -> impl Iterator<Item = [f32; 2]> {
    [x - 1.0, x, x + 1.0]
        .into_iter()
        .flat_map(move |u| [y - 1.0, y, y + 1.0].map(|v| [u, v]))
}

/// Sparse grid for live session generations. See the [module example](crate::visibility).
///
/// The tick owner bounds membership by admitting only live simulation sessions.
/// Storage grows with occupancy. No pair lists are retained. Crowded cells still
/// require examining their occupants, including when everyone shares one spawn.
#[derive(Default)]
pub struct Index {
    /// Latest accepted view for each session, used for direct pair queries.
    members: HashMap<SessionId, View>,
    /// Occupied cells keyed by the exact bits of their integral XY coordinates.
    cells: HashMap<[u32; 2], HashMap<SessionId, View>>,
}

/// Tick-owned updates and allocation-free queries.
impl Index {
    /// Inserts or moves session `id` to XYZ tile `position` with grid `width` in chunks.
    ///
    /// Supply positions accepted by [Simulation](crate::simulation::Simulation).
    /// Use a fresh session per admission and discard stale commands before insertion.
    /// Widths outside 12 through 20, invalid positions and unchanged views leave
    /// the index untouched and return no changes. The observer's radius is
    /// `8 * (width / 2 + 2)` tiles using integer division. Floors do not
    /// affect visibility. Returns each changed direction once, in unspecified order.
    /// See the [module example](crate::visibility).
    pub fn upsert(&mut self, id: SessionId, position: [f32; 3], width: u8) -> Vec<Change> {
        let Some(view) = View::new(position, width) else {
            return Vec::new();
        };
        self.replace(id, Some(view))
    }

    /// Forgets `id` and returns all its lost directed edges in unspecified order.
    ///
    /// A missing session yields no changes. See the [module example](crate::visibility).
    pub fn remove(&mut self, id: SessionId) -> Vec<Change> {
        self.replace(id, None)
    }

    /// Yields sessions that can see `id` once each, in unspecified order.
    ///
    /// Excludes the subject itself and yields nothing for an unknown session.
    /// See the [module example](crate::visibility).
    pub fn observers(&self, id: SessionId) -> impl Iterator<Item = SessionId> + '_ {
        let subject = self.members.get(&id).copied();
        self.candidates(subject, None)
            .filter_map(move |(observer, view)| {
                (observer != id && subject.is_some_and(|other| view.sees(other)))
                    .then_some(observer)
            })
    }

    /// Yields each current session whose inclusive horizontal view contains `tile`.
    ///
    /// The coordinates are whole X and Y tile positions. This allocation-free
    /// query includes sessions standing at the specified point on any floor.
    /// It needs no subject and yields matches in unspecified order.
    ///
    /// # Examples
    ///
    /// ```
    /// use world::{simulation::SessionId, visibility::Index};
    /// let mut index = Index::default();
    /// index.upsert(SessionId(1), [100.0, 100.0, 0.0], 12);
    /// index.upsert(SessionId(2), [128.0, 100.0, 1.0], 12);
    /// index.remove(SessionId(1));
    /// assert_eq!(index.observers_at([100, 100]).collect::<Vec<_>>(), [SessionId(2)]);
    /// ```
    pub fn observers_at(&self, tile: [u16; 2]) -> impl Iterator<Item = SessionId> + '_ {
        let point = View {
            xy: tile.map(f32::from),
            radius: 0.0,
        };
        self.candidates(Some(point), None)
            .filter_map(move |(observer, view)| view.sees(point).then_some(observer))
    }

    /// Tests an exact horizontal `point` against the view of session `observer`.
    ///
    /// The boundary is inclusive. Missing observers and invalid coordinates
    /// are outside the view. Fractional vehicle coordinates are never rounded.
    ///
    /// # Examples
    ///
    /// ```
    /// use world::{simulation::SessionId, visibility::Index};
    /// let mut index = Index::default();
    /// index.upsert(SessionId(1), [100.5, 100.0, 0.0], 13);
    /// assert!(index.contains_point(SessionId(1), [164.5, 164.0]));
    /// assert!(!index.contains_point(SessionId(1), [164.6, 164.0]));
    /// ```
    pub fn contains_point(&self, observer: SessionId, point: [f32; 2]) -> bool {
        point.iter().all(|v| (0.0..65536.0).contains(v))
            && self.members.get(&observer).is_some_and(|view| {
                view.sees(View {
                    xy: point,
                    radius: 0.0,
                })
            })
    }

    /// Returns whether `observer` sees `subject` using their current accepted positions.
    ///
    /// Missing sessions and self-pairs return false. See the [module example](crate::visibility).
    pub fn visible(&self, observer: SessionId, subject: SessionId) -> bool {
        observer != subject
            && self
                .members
                .get(&observer)
                .zip(self.members.get(&subject))
                .is_some_and(|(a, b)| a.sees(*b))
    }

    /// Visits each session and view near `before` or `after` exactly once.
    ///
    /// Absent views contribute no cells. Skipping overlap limits each update to
    /// at most 18 cell lookups even when the two positions are far apart.
    fn candidates(
        &self,
        before: Option<View>,
        after: Option<View>,
    ) -> impl Iterator<Item = (SessionId, View)> + '_ {
        let old = before.map(View::cell);
        let new = after.map(View::cell);
        let extra = new
            .filter(|_| new != old)
            .into_iter()
            .flat_map(neighborhood)
            .filter(move |[x, y]| {
                old.is_none_or(|[u, v]| (x - u).abs() > 1.0 || (y - v).abs() > 1.0)
            });
        old.into_iter()
            .flat_map(neighborhood)
            .chain(extra)
            .filter_map(|cell| self.cells.get(&cell.map(f32::to_bits)))
            .flatten()
            .map(|(&id, &view)| (id, view))
    }

    /// Compares the previous view of `id` to `next` and applies the replacement.
    ///
    /// An absent replacement removes the session. Returns only changed directed edges.
    fn replace(&mut self, id: SessionId, next: Option<View>) -> Vec<Change> {
        let previous = self.members.get(&id).copied();
        let mut changes = Vec::new();
        if previous == next {
            return changes;
        }
        for (peer, view) in self.candidates(previous, next) {
            if id == peer {
                continue;
            }
            let sees_peer = next.is_some_and(|v| v.sees(view));
            if sees_peer != previous.is_some_and(|v| v.sees(view)) {
                changes.push(Change {
                    observer: id,
                    subject: peer,
                    visible: sees_peer,
                });
            }
            let seen_by_peer = next.is_some_and(|v| view.sees(v));
            if seen_by_peer != previous.is_some_and(|v| view.sees(v)) {
                changes.push(Change {
                    observer: peer,
                    subject: id,
                    visible: seen_by_peer,
                });
            }
        }
        let old_cell = previous.map(|view| view.cell().map(f32::to_bits));
        let new_cell = next.map(|view| view.cell().map(f32::to_bits));
        if let Some(key) = old_cell
            && old_cell != new_cell
            && let Some(cell) = self.cells.get_mut(&key)
        {
            cell.remove(&id);
            if cell.is_empty() {
                self.cells.remove(&key);
            } else if cell.len() < cell.capacity() / 4 {
                // A former crowd must not keep a mostly empty bucket expensive to scan.
                cell.shrink_to_fit();
            }
        }
        if let Some((view, key)) = next.zip(new_cell) {
            self.members.insert(id, view);
            self.cells.entry(key).or_default().insert(id, view);
        } else {
            self.members.remove(&id);
        }
        changes
    }
}

#[cfg(test)]
#[path = "../tests/unit/visibility.rs"]
mod tests;
