//! Character motion and remote player removal for Build 42.
//!
//! Use a complete PlayerUpdateReliable envelope from the admitted session.
//! The caller remains responsible for checking whether the player could
//! have reached the reported position.
//!
//! # Examples
//!
//! Read a stationary player's fractional tile coordinates.
//!
//! ```
//! use protocol::connected::OnlineId;
//! use protocol::movement::{Error, Motion, Update, player_data_request, player_timeout};
//! let mut body = vec![0x86, 0, 13, 0, 0, 0];
//! for value in [125.5_f32, 96.25, 1.0, 0.0, 0.0, 0.0] {
//!     body.extend(value.to_be_bytes());
//! }
//! body.extend([0, 0x40, 0, 1, 0]);
//! body.extend(1.0_f32.to_be_bytes());
//! body.extend([0, 0xff, 0xff]);
//! assert_eq!(Update::decode(&body)?.position, [125.5, 96.25, 1.0]);
//! let motion = Motion::decode(&body)?;
//! assert_eq!(motion.position(), [125.5, 96.25, 1.0]);
//! // The world must approve the reported position before forwarding.
//! let remote = motion.encode(OnlineId(4))?;
//! assert_eq!(&remote[..5], &[0x86, 0, 13, 0, 4]);
//! assert_eq!(player_data_request(&[0x86, 0, 15, 0, 4])?, OnlineId(4));
//! assert_eq!(player_timeout(OnlineId(4))?, [0x86, 0, 105, 0, 4]);
//! # Ok::<(), Error>(())
//! ```

use std::f32::consts::PI;

use crate::{connected::OnlineId, login::take};

/// Reason a player message could not be used. See the [module example](crate::movement).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The envelope does not identify the expected game message.
    #[error("unexpected player message")]
    Message,
    /// Bytes are missing or extend beyond the expected fields.
    #[error("invalid player message length")]
    Length,
    /// The report belongs to a different local character slot.
    #[error("expected the primary player slot")]
    Slot,
    /// The OnlineID does not fit the client's player map.
    #[error("invalid player online ID")]
    OnlineId,
    /// The prediction type, disconnected player or vehicle hit needs a different handler.
    #[error("unsupported player movement state")]
    Unsupported,
    /// A coordinate, prediction value, animation variable or flag is invalid.
    #[error("invalid player update field")]
    Field,
}

/// A checked current position for the primary player. See the [module example](crate::movement).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Update {
    /// Fractional X and Y in tiles in `[0, 65536)`, then an integer floor from −32 to 31.
    pub position: [f32; 3],
}

/// Reads the client-to-server variant with a connection-local slot.
impl Update {
    /// Validates one complete game `body` and returns the position at the time of the report.
    ///
    /// The decoder preserves the reported coordinates without extrapolating
    /// along the direction of travel. It allocates no storage for animation
    /// variables. See the [module example](crate::movement).
    ///
    /// # Errors
    ///
    /// Returns [`Error`] for a wrong envelope, length or player slot, an
    /// unsupported movement state, an invalid variable list, a nonfinite
    /// value or a position or motion field outside its supported range.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        Ok(Self {
            position: Motion::decode(body)?.position(),
        })
    }
}

/// Animation values in the two layouts observed on foot.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Animation {
    /// One IdleSpeed variable.
    Idle {
        /// Playback speed of the stationary animation.
        speed: f32,
    },
    /// WalkInjury followed by WalkSpeed, even during some stationary predictions.
    Walk {
        /// Reported injury animation parameter.
        injury: f32,
        /// Playback speed of the walking animation.
        speed: f32,
    },
}

/// Prediction information for a remote observer, separate from the current position.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Prediction {
    /// No directional prediction.
    Static,
    /// Advance using the reported speed and travel angle.
    Moving,
    /// Follow the next path point.
    Path {
        /// Target X and Y in tiles. The floor is shared with the current position.
        waypoint: [f32; 2],
    },
}

/// An owned, validated on-foot report. See the [module example](crate::movement).
///
/// The report carries no account or online identity and borrows no packet
/// buffer. Its position still requires validation against the active session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    /// Current coordinates in tiles, before any client prediction.
    position: [f32; 3],
    /// Prediction mode and any additional waypoint.
    prediction: Prediction,
    /// Facing angle in radians.
    facing: f32,
    /// Travel angle in radians.
    direction: f32,
    /// Nonnegative reported speed in tiles per second.
    speed: f32,
    /// Prediction distance in eighths of a tile.
    distance: u8,
    /// Player state flags in network byte order.
    flags: [u8; 2],
    /// Validated animation values for this report.
    animation: Animation,
}

/// Reads primary reports and encodes the observer variant for another client.
impl Motion {
    /// Reads a complete client PlayerUpdateReliable `body` for local slot zero.
    ///
    /// Returns motion suitable for session validation. See the
    /// [module example](crate::movement).
    ///
    /// # Errors
    ///
    /// Rejects other envelopes or slots, unsupported prediction and animation
    /// layouts, invalid numbers, unsupported trailers and length mismatches.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let input = body.strip_prefix(&[0x86, 0, 13]).ok_or(Error::Message)?;
        Self::report(input)
    }

    /// Reads the unreliable player report `body` with the same primary-slot rules as [Self::decode].
    ///
    /// The caller performs authority and time checks before using the report.
    /// The reliable-only decoder continues to reject ID 14.
    ///
    /// # Errors
    ///
    /// Rejects any other envelope or unsupported position, flags, animation or slot.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::movement::Motion;
    /// let mut body = *include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/movement-walk.bin"));
    /// let position = Motion::decode(&body)?.position();
    /// body[2] = 14;
    /// assert_eq!(Motion::decode_unreliable(&body)?.position(), position);
    /// # Ok::<(), protocol::movement::Error>(())
    /// ```
    pub fn decode_unreliable(body: &[u8]) -> Result<Self, Error> {
        let input = body.strip_prefix(&[0x86, 0, 14]).ok_or(Error::Message)?;
        Self::report(input)
    }

    /// Reads the shared primary-slot payload in `input` without allocating.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent length, position, prediction or animation data.
    fn report(mut input: &[u8]) -> Result<Self, Error> {
        let [high, low, prediction] = take(&mut input).map_err(|_| Error::Length)?;
        if [high, low] != [0, 0] {
            return Err(Error::Slot);
        }
        match (prediction, input.len() + 6) {
            (0 | 1, 42 | 47) | (2, 50 | 55) => {}
            (0 | 1, _) => return Err(Error::Length),
            _ => return Err(Error::Unsupported),
        }
        let x = reading(&mut input)?;
        let y = reading(&mut input)?;
        let z = reading(&mut input)?;
        let facing = reading(&mut input)?;
        let direction = reading(&mut input)?;
        let speed = reading(&mut input)?;
        let [distance] = take(&mut input).map_err(|_| Error::Length)?;
        // Type zero can retain a speed. Type one quantizes the next 1.2
        // seconds of movement to eighths of a tile, including zero.
        if !(0.0..65536.0).contains(&x)
            || !(0.0..65536.0).contains(&y)
            || !(-32.0..=31.0).contains(&z)
            || z.fract() != 0.0
            || !(-PI..=PI).contains(&facing)
            || !(-PI..=PI).contains(&direction)
            || speed < 0.0
            || (prediction != 1 && distance != 0)
            || distance > 127
            || (distance > 0 && speed == 0.0)
            || (prediction == 1 && distance == 0 && speed * 1.2 * 8.0 >= 1.0)
        {
            return Err(Error::Field);
        }
        let prediction = match prediction {
            0 => Prediction::Static,
            1 => Prediction::Moving,
            2 => {
                let waypoint = [reading(&mut input)?, reading(&mut input)?];
                if !waypoint.iter().all(|n| (0.0..65536.0).contains(n)) {
                    return Err(Error::Field);
                }
                Prediction::Path { waypoint }
            }
            _ => return Err(Error::Unsupported),
        };
        let [high, low, count] = take(&mut input).map_err(|_| Error::Length)?;
        let animation = match count {
            1 => Animation::Idle {
                speed: variable(&mut input, 0)?,
            },
            2 => Animation::Walk {
                injury: variable(&mut input, 1)?,
                speed: variable(&mut input, 2)?,
            },
            _ => return Err(Error::Field),
        };
        match input {
            [0, 0xff, 0xff] => Ok(Self {
                position: [x, y, z],
                prediction,
                facing,
                direction,
                speed,
                distance,
                flags: [high, low],
                animation,
            }),
            [0 | 1, _, _] => Err(Error::Unsupported),
            [_, _, _] => Err(Error::Field),
            _ => Err(Error::Length),
        }
    }

    /// Returns the reported X, Y and integer floor in tiles, without prediction.
    ///
    /// See the [module example](crate::movement).
    pub fn position(&self) -> [f32; 3] {
        self.position
    }

    /// Reports whether the client signals running or sprinting.
    ///
    /// Use this hint to interrupt a timed action after accepting the movement.
    /// It does not authorize speed or displacement. See the [module example](crate::movement).
    pub fn running(&self) -> bool {
        u16::from_be_bytes(self.flags) & 0x0018 != 0
    }

    /// Builds the observer's PlayerUpdateReliable envelope for the moving player's `id`.
    ///
    /// Supply the sender's server-assigned OnlineID after world validation.
    /// The caller can reuse this body for observers on reliable ordered
    /// channel 5. See the [module example](crate::movement).
    ///
    /// # Errors
    ///
    /// Rejects OnlineIDs outside 0 through 1023.
    pub fn encode(&self, id: OnlineId) -> Result<Vec<u8>, Error> {
        let [high, low] = checked_id(id)?.0.to_be_bytes();
        let kind = match self.prediction {
            Prediction::Static => 0,
            Prediction::Moving => 1,
            Prediction::Path { .. } => 2,
        };
        let mut body = Vec::with_capacity(55);
        body.extend([0x86, 0, 13, high, low, kind]);
        body.extend_from_slice(self.position.map(f32::to_be_bytes).as_flattened());
        body.extend(self.facing.to_be_bytes());
        body.extend(self.direction.to_be_bytes());
        body.extend(self.speed.to_be_bytes());
        body.push(self.distance);
        if let Prediction::Path { waypoint } = self.prediction {
            body.extend_from_slice(waypoint.map(f32::to_be_bytes).as_flattened());
        }
        body.extend(self.flags);
        match self.animation {
            Animation::Idle { speed } => {
                body.extend([1, 0]);
                body.extend(speed.to_be_bytes());
            }
            Animation::Walk { injury, speed } => {
                body.extend([2, 1]);
                body.extend(injury.to_be_bytes());
                body.push(2);
                body.extend(speed.to_be_bytes());
            }
        }
        body.extend([0, 0xff, 0xff]);
        Ok(body)
    }
}

/// Reads the requested remote OnlineID from a complete PlayerDataRequest `body`.
///
/// The caller must resolve the ID against current membership and check
/// visibility before replying. See the [module example](crate::movement).
///
/// # Errors
///
/// Rejects a wrong envelope, a missing or trailing byte, or an OnlineID
/// outside 0 through 1023.
pub fn player_data_request(body: &[u8]) -> Result<OnlineId, Error> {
    let payload = body.strip_prefix(&[0x86, 0, 15]).ok_or(Error::Message)?;
    let id = OnlineId(i16::from_be_bytes(
        payload.try_into().map_err(|_| Error::Length)?,
    ));
    checked_id(id)
}

/// Encodes a PlayerTimeout envelope to remove `id` from an observer's scene.
///
/// Send this five-byte body with reliable unordered delivery. It does not
/// close the observer's connection. See the [module example](crate::movement).
///
/// # Errors
///
/// Rejects OnlineIDs outside 0 through 1023.
pub fn player_timeout(id: OnlineId) -> Result<[u8; 5], Error> {
    let [high, low] = checked_id(id)?.0.to_be_bytes();
    Ok([0x86, 0, 105, high, low])
}

/// Returns `id` if it can identify a player on the receiving client.
///
/// # Errors
///
/// Rejects `id` outside the client's OnlineID range.
fn checked_id(id: OnlineId) -> Result<OnlineId, Error> {
    if !(0..1024).contains(&id.0) {
        return Err(Error::OnlineId);
    }
    Ok(id)
}

/// Consumes one animation variable from `input` and returns its value for `id`.
///
/// # Errors
///
/// Rejects a missing or unexpected ID and a truncated or nonfinite value.
fn variable(input: &mut &[u8], id: u8) -> Result<f32, Error> {
    if take(input).map_err(|_| Error::Length)? != [id] {
        return Err(Error::Field);
    }
    reading(input)
}

/// Consumes one big-endian float from `input` and returns its finite value.
///
/// # Errors
///
/// Leaves a short input unchanged. A nonfinite value is consumed and rejected.
fn reading(input: &mut &[u8]) -> Result<f32, Error> {
    let value = f32::from_be_bytes(take(input).map_err(|_| Error::Length)?);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Field)
    }
}
