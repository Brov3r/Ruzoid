//! Clock-driven battery readings for running stationary radios.
//!
//! The initial calibration is immutable. Replaying a saved world's active
//! minutes produces the same floating-point sequence as continuous play.
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//! use world::radio::Battery;
//! let Some(mut radio) = Battery::new(0.5, 0.125, Duration::ZERO) else {
//!     return;
//! };
//! assert!(radio.advance(Duration::from_secs(15)));
//! assert_eq!(radio.charge(), 0.0);
//! ```

use std::time::Duration;

/// Converts total active real time `elapsed` to whole minutes on the 16× clock.
fn minutes(elapsed: Duration) -> u128 {
    elapsed.as_millis() / 3750
}

/// A running battery with bounded replay cost, switched off permanently at zero.
///
/// See the [clock example](crate::radio).
pub struct Battery {
    /// Remaining fraction in the inclusive unit interval.
    charge: f32,
    /// Fraction consumed each game minute.
    drain: f32,
    /// Last whole game minute accounted for.
    minute: u128,
    /// Phase of the ten-minute reporting period, relative to installation.
    phase: u8,
}

/// Advances charge independently of observers and network delivery.
impl Battery {
    /// Calibrates one running receiver at world time `installed`.
    ///
    /// Returns no battery for nonpositive or nonfinite `charge`, charge above
    /// one or a `drain` outside 0.0001 through 1 per game minute. This local
    /// rate bound limits even a full restart to fewer than 10,100 subtractions.
    /// See the [clock example](crate::radio).
    pub fn new(charge: f32, drain: f32, installed: Duration) -> Option<Self> {
        (charge > 0.0 && charge <= 1.0 && (0.0001..=1.0).contains(&drain)).then_some(Self {
            charge,
            drain,
            minute: minutes(installed),
            phase: 0,
        })
    }

    /// Returns the current fraction, including zero after exhaustion.
    ///
    /// See the [clock example](crate::radio).
    pub fn charge(&self) -> f32 {
        self.charge
    }

    /// Advances to total active time `elapsed` and returns whether a reading is due.
    ///
    /// Crossing a one-percent boundary, completing ten minutes or reaching zero
    /// produces a reading. Duplicate or older timestamps cannot restore energy.
    /// Missed intervals coalesce to one reading. See the [clock example](crate::radio).
    pub fn advance(&mut self, elapsed: Duration) -> bool {
        let until = minutes(elapsed);
        let mut due = false;
        while self.minute < until && self.charge > 0.0 {
            self.minute += 1;
            self.phase = (self.phase + 1) % 10;
            let threshold = self.charge - self.charge % 0.01;
            self.charge = (self.charge - self.drain).max(0.0);
            due |= self.phase == 0 || self.charge < threshold || self.charge == 0.0;
        }
        due
    }
}

#[cfg(test)]
#[path = "../tests/unit/radio.rs"]
mod tests;
