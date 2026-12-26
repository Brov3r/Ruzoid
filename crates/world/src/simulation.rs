//! Single-owner player membership, movement and elapsed simulation time.
//!
//! The caller advances the clock once per game tick. Permanent player keys
//! and per-connection identities stay independent of client-visible slots.
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//! use world::simulation::{Player, PlayerId, SessionId, Simulation};
//! let mut world = Simulation::new(2048);
//! let id = PlayerId(81);
//! let session = SessionId(12);
//! world.enter(id, Player { session, position: [10.5, 15.5, 0.0], width: 13 })?;
//! world.advance(Duration::from_millis(50));
//! assert_eq!(world.elapsed(), Duration::from_millis(50));
//! assert!(world.update_position(id, session, [11.0, 15.5, 0.0]));
//! assert_eq!(world.position(id, session), Some([11.0, 15.5, 0.0]));
//! assert!(world.leave(id, session));
//! # Ok::<(), world::simulation::AdmissionError>(())
//! ```

use std::{collections::HashMap, time::Duration};
use thiserror::Error;

/// Immediate travel allowance in tiles for a newly admitted player.
const INITIAL_DISTANCE: f64 = 3.0;
/// Ruzoid's permissive foot movement rate in tiles per active real second.
const TILES_PER_SECOND: f64 = 15.0;
/// Maximum travel in tiles after a period without accepted movement.
pub(crate) const MAX_DISTANCE: f64 = 30.0;
/// Vertical movement allowance replenished per active real second.
const FLOORS_PER_SECOND: f64 = 2.0;
/// Even after a long pause, a single report cannot skip a whole intervening floor.
const MAX_VERTICAL: f64 = 1.0;

/// Persistent account identity for the primary character. See [the example](crate::simulation).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayerId(
    /// Stable database key independent of the current connection.
    pub i64,
);

/// Process-local connection identity. See [the example](crate::simulation).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionId(
    /// Monotonic generation assigned by the transport owner.
    pub u64,
);

/// The live primary character owned by a [Simulation]. See [the example](crate::simulation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    /// Connection generation permitted to update or remove this player.
    pub session: SessionId,
    /// Authoritative tile coordinates and floor from the saved character.
    pub position: [f32; 3],
    /// Effective side length of the client's visible chunk grid, in chunks.
    pub width: u8,
}

/// Reason a [Simulation::enter] request left the world unchanged. See [the example](crate::simulation).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum AdmissionError {
    /// The account already has an active session.
    #[error("player already active")]
    Duplicate,
    /// No more players fit in this simulation.
    #[error("world at capacity")]
    Full,
    /// The saved coordinates or view width are outside the supported range.
    #[error("invalid player state")]
    Invalid,
}

/// Returns whether `position` lies within the same tile and floor bounds used by saves.
pub(crate) fn valid_position([x, y, z]: [f32; 3]) -> bool {
    (0.0..65536.0).contains(&x) && (0.0..65536.0).contains(&y) && (-32.0..=31.0).contains(&z)
}

/// Movement credit belongs to the current session and expires with its membership.
struct Occupant {
    /// Live player, including the last accepted coordinates.
    player: Player,
    /// Active world time when the remaining allowances were last computed.
    sampled_at: Duration,
    /// Remaining three-dimensional travel distance in tiles.
    distance: f64,
    /// Remaining absolute change in elevation, measured in floors.
    vertical: f64,
}

/// Mutable world state owned exclusively by the tick loop. See [the example](crate::simulation).
///
/// Membership changes only touch the affected player. Advancing the clock
/// requires no scan of idle characters.
pub struct Simulation {
    /// Configured upper bound on simultaneously active players.
    capacity: usize,
    /// Live players keyed by persistent identity.
    players: HashMap<PlayerId, Occupant>,
    /// Real time spent with at least one player in the world.
    elapsed: Duration,
}

/// Tick-boundary operations with no network or disk access.
impl Simulation {
    /// Creates an empty [Simulation] allowing at most `capacity` players.
    ///
    /// A zero capacity rejects all admissions. The map grows on demand.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            players: HashMap::new(),
            elapsed: Duration::ZERO,
        }
    }

    /// Inserts `player` under `id` until the matching session leaves. See [Simulation].
    ///
    /// # Errors
    ///
    /// Rejects invalid tile coordinates, invalid view width, a duplicate
    /// account or a full world without changing existing membership.
    pub fn enter(&mut self, id: PlayerId, player: Player) -> Result<(), AdmissionError> {
        if !valid_position(player.position) || !(12..=20).contains(&player.width) {
            return Err(AdmissionError::Invalid);
        }
        if self.players.contains_key(&id) {
            return Err(AdmissionError::Duplicate);
        }
        if self.players.len() >= self.capacity {
            return Err(AdmissionError::Full);
        }
        self.players.insert(
            id,
            Occupant {
                player,
                sampled_at: self.elapsed,
                distance: INITIAL_DISTANCE,
                vertical: MAX_VERTICAL,
            },
        );
        Ok(())
    }

    /// Returns the last accepted XYZ tile coordinates of `id` owned by `session`.
    ///
    /// Missing players and stale generations return `None`. See the [module example](crate::simulation).
    pub fn position(&self, id: PlayerId, session: SessionId) -> Option<[f32; 3]> {
        let current = self.players.get(&id)?;
        (current.player.session == session).then_some(current.player.position)
    }

    /// Projects a validated vehicle seat or exit `position` onto `id` in `session`.
    ///
    /// The caller must derive the position from a vehicle under world control.
    /// Returns false for a stale session or an invalid location. Riding does
    /// not accrue walking credit. See the [admission example](crate::simulation).
    pub fn place_passenger(
        &mut self,
        id: PlayerId,
        session: SessionId,
        position: [f32; 3],
    ) -> bool {
        let Some(current) = self.players.get_mut(&id) else {
            return false;
        };
        if current.player.session != session || !valid_position(position) {
            return false;
        }
        current.player.position = position;
        current.sampled_at = self.elapsed;
        current.distance = 3.0;
        current.vertical = 1.0;
        true
    }

    /// Accepts a changed `position` for `id` only while `session` owns the player.
    ///
    /// Ruzoid allows three tiles initially and replenishes 15 tiles per active
    /// real second, up to 30. Vertical travel also consumes a separate one-floor
    /// allowance replenished at two floors per second. Every accepted segment
    /// consumes its full length, including backtracking between ticks.
    ///
    /// Returns `true` only when the stored XYZ coordinates change. Missing or
    /// stale sessions, unchanged coordinates, non-finite or out-of-world values
    /// and excess travel leave both the position and allowances unchanged.
    /// See the [module example](crate::simulation).
    pub fn update_position(
        &mut self,
        id: PlayerId,
        session: SessionId,
        position: [f32; 3],
    ) -> bool {
        self.update_position_if(id, session, position, |_, _| true)
    }

    /// Checks movement credit and `clear` before committing `position` for `id` and `session`.
    ///
    /// Calls `clear` once with the approved and proposed positions, in that order,
    /// only for a valid change within the current session's travel allowance.
    /// Returns false without consuming credit for a blocked or invalid segment.
    /// See [Self::update_position] for time and distance limits.
    ///
    /// # Examples
    ///
    /// ```
    /// use world::simulation::{Player, PlayerId, SessionId, Simulation};
    /// let mut world = Simulation::new(1);
    /// let session = SessionId(5);
    /// let id = PlayerId(7);
    /// world.enter(id, Player { session, position: [1.5, 2.5, 0.], width: 13 })?;
    /// assert!(!world.update_position_if(id, session, [2.5, 2.5, 0.], |_, _| false));
    /// assert_eq!(world.position(id, session), Some([1.5, 2.5, 0.]));
    /// # Ok::<(), world::simulation::AdmissionError>(())
    /// ```
    pub fn update_position_if(
        &mut self,
        id: PlayerId,
        session: SessionId,
        position: [f32; 3],
        clear: impl FnOnce([f32; 3], [f32; 3]) -> bool,
    ) -> bool {
        let Some(current) = self.players.get_mut(&id) else {
            return false;
        };
        if current.player.session != session
            || current.player.position == position
            || !valid_position(position)
        {
            return false;
        }
        // Charge against the owner's clock once per accepted segment. Packet
        // timestamps and packet count cannot replenish either allowance.
        let seconds = self
            .elapsed
            .saturating_sub(current.sampled_at)
            .as_secs_f64();
        let vertical = (current.vertical + seconds * FLOORS_PER_SECOND).min(MAX_VERTICAL);
        let distance = (current.distance + seconds * TILES_PER_SECOND).min(MAX_DISTANCE);
        let [x, y, z] = current.player.position.map(f64::from);
        let [next_x, next_y, next_z] = position.map(f64::from);
        let dx = next_x - x;
        let dy = next_y - y;
        let dz = (next_z - z).abs();
        let length = (dx * dx + dy * dy + dz * dz).sqrt();
        if dz > vertical || length > distance || !clear(current.player.position, position) {
            return false;
        }
        current.player.position = position;
        current.sampled_at = self.elapsed;
        current.distance = distance - length;
        current.vertical = vertical - dz;
        true
    }

    /// Removes `id` only if `session` still owns it. See [Simulation].
    ///
    /// Returns false for a missing player or a late disconnect after reconnection.
    pub fn leave(&mut self, id: PlayerId, session: SessionId) -> bool {
        if let std::collections::hash_map::Entry::Occupied(entry) = self.players.entry(id)
            && entry.get().player.session == session
        {
            entry.remove();
            return true;
        }
        false
    }

    /// Adds the monotonic tick `delta` while the world is populated. See [Simulation].
    ///
    /// Time saturates at the largest representable duration.
    pub fn advance(&mut self, delta: Duration) {
        if !self.players.is_empty() {
            self.elapsed = self.elapsed.saturating_add(delta);
        }
    }

    /// Returns active real time since this [Simulation] started, excluding idle ticks.
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }
}
