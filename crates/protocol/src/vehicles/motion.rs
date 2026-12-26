//! Owner reports for game IDs 71 and 72 on Build 42.23.0.
//!
//! The caller verifies authority, clock divergence and sample ordering
//! against the current vehicle before using any physics values.
//!
//! # Examples
//!
//! ```
//! use protocol::vehicles::motion::{Delivery, Motion, Transmission};
//! let sample = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/motion-reverse.bin"));
//! let motion = Motion::decode(sample)?;
//! assert_eq!(motion.delivery, Delivery::Reliable);
//! assert_eq!(motion.transmission, Transmission::Reverse);
//! assert!(motion.speed_kmh < 0.0);
//! assert_eq!(motion.encode()?, sample);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::{
    login::{Error, take},
    objects::VehicleId,
};

/// Message type selected by the vehicle's physics owner. See [Motion].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    /// Reliable ID 71 without ordering.
    Reliable,
    /// Unreliable ID 72 without ordering.
    Unreliable,
}

/// Transmission state independent of signed speed. See [Motion].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Transmission {
    /// Reverse, ordinal zero.
    Reverse,
    /// Neutral, ordinal one.
    Neutral,
    /// One-based forward gear.
    Forward(
        /// Gear number from one through eight.
        u8,
    ),
}

/// Physics values for one wheel in vehicle order. See [Motion].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    /// Signed steering value.
    pub steering: f32,
    /// Accumulated rotation.
    pub rotation: f32,
    /// Wheel skid value.
    pub skid: f32,
    /// Suspension length from the physics simulation.
    pub suspension: f32,
}

/// A four-wheel vehicle report on either observed delivery path. See the [module example](self).
pub type Motion = Sample<4>;

/// A report with no wheel records. Only unreliable delivery was observed.
///
/// # Examples
///
/// ```
/// use protocol::vehicles::motion::WheellessMotion;
/// let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
///     "/tests/fixtures/vehicles/motion-no-wheels.bin"));
/// let sample = WheellessMotion::decode(bytes)?;
/// assert!(sample.wheels.is_empty());
/// assert_eq!(sample.encode()?, bytes);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub type WheellessMotion = Sample<0>;

/// One complete report with `N` wheel records. See [Motion] and [WheellessMotion].
///
/// The caller selects the count independently of the untrusted wire field.
/// Only zero and four have observed encodings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample<const N: usize> {
    /// Delivery type and corresponding game ID.
    pub delivery: Delivery,
    /// Vehicle in the current world.
    pub vehicle: VehicleId,
    /// Physics simulation timestamp in milliseconds.
    pub time_ms: i64,
    /// Signed force supplied by the owner.
    pub force: f32,
    /// World X and Y in tiles, followed by physics height.
    pub position: [f32; 3],
    /// Orientation quaternion in X, Y, Z, W order.
    pub rotation: [f32; 4],
    /// Linear velocity in the simulation's native axis order.
    pub velocity: [f32; 3],
    /// Engine speed.
    pub engine_speed: f32,
    /// Throttle input.
    pub throttle: f32,
    /// Current transmission state.
    pub transmission: Transmission,
    /// Wheel records in the order sent by the physics owner.
    pub wheels: [Wheel; N],
    /// Signed vehicle speed in kilometers per hour.
    pub speed_kmh: f32,
}

/// Reads `N` consecutive floats from `input` in big-endian order.
///
/// # Errors
///
/// Rejects a missing component or a nonfinite value.
fn floats<const N: usize>(input: &mut &[u8]) -> Result<[f32; N], Error> {
    let mut values = [0.0; N];
    for value in &mut values {
        *value = f32::from_be_bytes(take(input)?);
        if !value.is_finite() {
            return Err(Error::Field);
        }
    }
    Ok(values)
}

/// Appends finite `values` in big-endian order to the private `body`.
///
/// # Errors
///
/// Rejects a nonfinite component. The caller discards any partial body.
fn append(body: &mut Vec<u8>, values: &[f32]) -> Result<(), Error> {
    for v in values {
        if !v.is_finite() {
            return Err(Error::Field);
        }
        body.extend(v.to_be_bytes());
    }
    Ok(())
}

/// Converts complete game envelopes to and from reports with `N` wheels.
impl<const N: usize> Sample<N> {
    /// Returns the full game length in bytes and wheel count for `delivery`.
    ///
    /// # Errors
    ///
    /// Rejects combinations absent from the driving samples.
    fn layout(delivery: Delivery) -> Result<(usize, i16), Error> {
        match (N, delivery) {
            (4, _) => Ok((136, 4)),
            (0, Delivery::Unreliable) => Ok((72, 0)),
            _ => Err(Error::Field),
        }
    }

    /// Reads a complete client `body` without allocating for wheel data.
    ///
    /// See the [module example](crate::vehicles::motion).
    ///
    /// # Errors
    ///
    /// Rejects wrong message IDs, invalid vehicle IDs, unknown transmission
    /// values, nonfinite components, other wheel counts and invalid lengths.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut input = body;
        let delivery = match take(&mut input)? {
            [0x86, 0, 71] => Delivery::Reliable,
            [0x86, 0, 72] => Delivery::Unreliable,
            _ => return Err(Error::Message),
        };
        let (length, count) = Self::layout(delivery)?;
        if body.len() != length {
            return Err(Error::Length);
        }
        let vehicle = VehicleId(i16::from_be_bytes(take(&mut input)?));
        if !(0..i16::MAX).contains(&vehicle.0) {
            return Err(Error::Index);
        }
        let time_ms = i64::from_be_bytes(take(&mut input)?);
        let [force] = floats(&mut input)?;
        let position = floats(&mut input)?;
        let rotation = floats(&mut input)?;
        let velocity = floats(&mut input)?;
        let [engine_speed, throttle] = floats(&mut input)?;
        let transmission = match take(&mut input)? {
            [0] => Transmission::Reverse,
            [1] => Transmission::Neutral,
            [n @ 2..=9] => Transmission::Forward(n - 1),
            _ => return Err(Error::Field),
        };
        if i16::from_be_bytes(take(&mut input)?) != count {
            return Err(Error::Length);
        }
        let mut wheels = [Wheel::default(); N];
        for wheel in &mut wheels {
            let [steering, rotation, skid, suspension] = floats(&mut input)?;
            *wheel = Wheel {
                steering,
                rotation,
                skid,
                suspension,
            };
        }
        let [speed_kmh] = floats(&mut input)?;
        Ok(Self {
            delivery,
            vehicle,
            time_ms,
            force,
            position,
            rotation,
            velocity,
            engine_speed,
            throttle,
            transmission,
            wheels,
            speed_kmh,
        })
    }

    /// Writes a complete owner report preserving the delivery type.
    ///
    /// See the [module example](crate::vehicles::motion).
    ///
    /// # Errors
    ///
    /// Rejects invalid identifiers, unsupported delivery, wheel count, gear
    /// or nonfinite values without returning partial bytes.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if !(0..i16::MAX).contains(&self.vehicle.0) {
            return Err(Error::Index);
        }
        let id = match self.delivery {
            Delivery::Reliable => 71,
            Delivery::Unreliable => 72,
        };
        let gear = match self.transmission {
            Transmission::Reverse => 0,
            Transmission::Neutral => 1,
            Transmission::Forward(n @ 1..=8) => n + 1,
            Transmission::Forward(_) => return Err(Error::Field),
        };
        let (length, count) = Self::layout(self.delivery)?;
        let mut body = Vec::with_capacity(length);
        body.extend([0x86, 0, id]);
        body.extend(self.vehicle.0.to_be_bytes());
        body.extend(self.time_ms.to_be_bytes());
        append(&mut body, &[self.force])?;
        append(&mut body, &self.position)?;
        append(&mut body, &self.rotation)?;
        append(&mut body, &self.velocity)?;
        append(&mut body, &[self.engine_speed, self.throttle])?;
        body.push(gear);
        body.extend(count.to_be_bytes());
        for w in self.wheels {
            append(&mut body, &[w.steering, w.rotation, w.skid, w.suspension])?;
        }
        append(&mut body, &[self.speed_kmh])?;
        Ok(body)
    }
}
