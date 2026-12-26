//! Ordered cell readiness for the current primary-player generation.

use super::*;
use protocol::environment::ServerMap;

/// Projects an accepted `position` onto tiles and the grid minimum for `width` chunks.
///
/// Both pairs are in XY order. Reject invalid horizontal coordinates before
/// conversion. The client divides whole chunk coordinates with integer division,
/// including a negative intermediate at the western and northern map edges.
fn grid_position([x, y, _]: [f32; 3], width: u8) -> Option<([i32; 2], [i32; 2])> {
    if !(0.0..65536.0).contains(&x) || !(0.0..65536.0).contains(&y) {
        return None;
    }
    // Both floored values are exact integers in the checked map range.
    let center = [x.floor() as i32, y.floor() as i32];
    let minimum = center.map(|tile| (tile / 8 - i32::from(width / 2)) / 8);
    Some((center, minimum))
}

/// Reads the same position published by the walking and passenger simulations.
impl Hub {
    /// Advertises complete server cells at admission and each change of grid minimum.
    ///
    /// A busy mailbox retains the previous successful minimum, so the next
    /// tick can coalesce a burst of movement without replaying stale grids.
    pub(in crate::udp) fn publish_grid(&mut self) {
        let Some(coverage) = self.coverage else {
            return;
        };
        for viewer in self.members.values_mut() {
            if !matches!(viewer.width, 13 | 15)
                || viewer.inventory.is_none()
                || viewer.changes.as_ref().is_none_or(|tx| tx.is_closed())
            {
                continue;
            }
            let Some((center, minimum)) = grid_position(viewer.position, viewer.width) else {
                continue;
            };
            if viewer.last_grid == Some(minimum) || viewer.mailbox.tx.capacity() == 0 {
                continue;
            }
            let [x, y] = minimum;
            let mut cells = [false; 9];
            for (slot, (dx, dy)) in cells
                .iter_mut()
                .zip((0..3).flat_map(|dy| (0..3).map(move |dx| (dx, dy))))
            {
                *slot = coverage.loaded([x + dx, y + dy]);
            }
            let message = ServerMap {
                center,
                loaded: cells,
            };
            let body = match message.encode_with_width(viewer.width) {
                Ok(bytes) => bytes.into(),
                Err(error) => {
                    tracing::debug!(
                        ?error,
                        online_id = viewer.id.0,
                        "invalid server map position"
                    );
                    continue;
                }
            };
            if viewer.mailbox.inventory(body, 4) {
                viewer.last_grid = Some(minimum);
            }
        }
    }
}
