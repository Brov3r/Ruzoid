//! Server-timed movement bounds for a single ground-level vehicle.
//!
//! A proposal is independent of the installed state until the owner accepts
//! the driving action. Client timestamps order samples but never buy distance.
//!
//! # Examples
//!
//! ```
//! use world::vehicles::driving::Drive;
//! let Some(parked) = Drive::parked([1200.0, 3400.0], [0.0, 1.0]) else {
//!     return;
//! };
//! let grant = parked.grant(100);
//! let moved = grant.propose(150, 150, [1200.0, 3400.5, 0.32], [0.0, 0.0, 0.0, 1.0], 15.0);
//! assert_eq!(moved.map(|pose| pose.position()), Some([1200.0, 3400.5]));
//! ```

use std::time::Duration;

/// Conservative travel and rotation budgets shared by all delivery modes.
///
/// See the [movement example](crate::vehicles::driving).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    /// Ground coordinates in tiles, with room for doors and seats inside the world.
    position: [f32; 2],
    /// Normalized Y and W quaternion components for ground placement.
    heading: [f32; 2],
    /// Last accepted absolute speed in kilometres per hour.
    speed: f32,
    /// Latest synchronized client sample in milliseconds.
    sample: Option<i64>,
    /// Time of the previous movement budget calculation, from the server clock.
    at: u64,
    /// Remaining travel in tiles.
    distance: f32,
    /// Remaining angle in radians.
    angle: f32,
}

/// Validates the location and computes replacements without mutating a live car.
impl Drive {
    /// Restores a stopped car at `position` with saved `heading`.
    ///
    /// Returns no pose outside the ground bounds or for a non-unit rotation.
    /// See the [example](crate::vehicles::driving).
    pub fn parked(position: [f32; 2], heading: [f32; 2]) -> Option<Self> {
        let [y, w] = heading;
        if !position.iter().all(|v| (4.0..65532.0).contains(v))
            || !(0.99999..=1.00001).contains(&(y * y + w * w))
        {
            return None;
        }
        Some(Self {
            position,
            heading,
            speed: 0.0,
            sample: None,
            at: 0,
            distance: 0.0,
            angle: 0.0,
        })
    }

    /// Starts a new driver's bounded movement window at server time `now_ms`.
    ///
    /// See the [example](crate::vehicles::driving).
    pub fn grant(self, now_ms: u64) -> Self {
        Self {
            sample: None,
            at: now_ms,
            distance: 0.75,
            angle: 0.25,
            speed: 0.0,
            ..self
        }
    }

    /// Returns the last accepted ground position. See the [example](crate::vehicles::driving).
    pub fn position(self) -> [f32; 2] {
        self.position
    }

    /// Returns normalized yaw components Y and W. See the [example](crate::vehicles::driving).
    pub fn heading(self) -> [f32; 2] {
        self.heading
    }

    /// Reports whether door and seat operations are possible at this speed.
    ///
    /// Allows low-speed physics jitter. See the [example](crate::vehicles::driving).
    pub fn stopped(self) -> bool {
        self.speed <= 1.0
    }

    /// Checks a driver report at `sample_ms` against the server's `now_ms`.
    ///
    /// `position` uses XY tiles and physics height. `rotation` is an XYZW
    /// quaternion. `speed_kmh` is signed. Returns a replacement with debited
    /// budgets, or no proposal for stale time, unsupported tilt, excess travel
    /// or rotation. See the [example](crate::vehicles::driving).
    pub fn propose(
        self,
        now_ms: u64,
        sample_ms: i64,
        position: [f32; 3],
        rotation: [f32; 4],
        speed_kmh: f32,
    ) -> Option<Self> {
        let sample = u64::try_from(sample_ms).ok()?;
        let [x, y, height] = position;
        let [qx, qy, qz, qw] = rotation;
        let norm = rotation.iter().map(|n| n * n).sum::<f32>();
        if sample.abs_diff(now_ms) >= 1000
            || self.sample.is_some_and(|last| last >= sample_ms)
            || !(0.0..=1.5).contains(&height)
            || !(-180.0..=180.0).contains(&speed_kmh)
            || !(0.995..=1.005).contains(&norm)
            || qx * qx + qz * qz > 0.08
        {
            return None;
        }
        let length = qy.hypot(qw);
        let mut next = Self::parked([x, y], [qy / length, qw / length])?;
        let delta = Duration::from_millis(now_ms.checked_sub(self.at)?.min(500)).as_secs_f32();
        let [old_y, old_w] = self.heading;
        let [new_y, new_w] = next.heading;
        let turn = 2.0 * (new_y * old_w - new_w * old_y).abs().min(1.0).asin();
        let [px, py] = self.position;
        // A sender cannot buy movement with repeated samples in a single tick.
        let rate = 3.0 + self.speed.max(speed_kmh.abs()) / 3.6;
        next.distance = (self.distance + delta * rate).min(18.0) - (x - px).hypot(y - py);
        next.angle = (self.angle + delta * 4.0).min(1.75) - turn;
        if next.distance < 0.0 || next.angle < 0.0 {
            return None;
        }
        next.sample = Some(sample_ms);
        next.at = now_ms;
        next.speed = speed_kmh.abs();
        Some(next)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/vehicles/driving.rs"]
mod tests;
