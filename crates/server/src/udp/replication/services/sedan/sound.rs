//! Per-listener registration and deltas for the installed engine's network sound.

use super::*;
use protocol::{
    reference::{self, Direction, Value::*},
    vehicles::motion::{Motion, Transmission},
};

/// Quantized motion properties held until the next accepted driver report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Wheels {
    /// Engine revolutions per minute in hundreds, expressed as whole RPM.
    rpm: i16,
    /// Signed low byte of speed in km/h.
    speed: i8,
    /// Reverse −1, neutral 0 or a forward gear.
    gear: i8,
    /// Minimum wheel skid scaled by 100.
    skid: i8,
    /// Maximum absolute wheel steering scaled by 100.
    steering: i8,
}

/// Returns the low signed byte of the truncated finite `value`.
///
/// Callers bound speeds, steering and skid to the interval −180 through
/// 200 before conversion, so the intermediate integer is exactly representable.
fn signed_byte(value: f32) -> i8 {
    let integer = value.trunc() as i32;
    let [low, ..] = integer.to_le_bytes();
    i8::from_le_bytes([low])
}

/// Converts approved ground motion to the client's compact sound parameters.
impl Wheels {
    /// Derives the next state from a bounded `sample`.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable RPM or forward gear values.
    pub(super) fn project(sample: &Motion) -> Result<Self, Error> {
        let gear = match sample.transmission {
            Transmission::Reverse => -1,
            Transmission::Neutral => 0,
            Transmission::Forward(n) => i8::try_from(n).map_err(|_| Error::Index)?,
        };
        let skid = sample
            .wheels
            .iter()
            .map(|wheel| wheel.skid)
            .fold(1., f32::min);
        let steering = sample
            .wheels
            .iter()
            .map(|wheel| wheel.steering.abs())
            .fold(0., f32::max);
        // Engine speed has already passed the 0..=15000 bound.
        let hundreds = (sample.engine_speed / 100.).floor() as i32;
        Ok(Self {
            rpm: i16::try_from(hundreds * 100).map_err(|_| Error::Field)?,
            speed: signed_byte(sample.speed_kmh),
            gear,
            skid: signed_byte(skid * 100.),
            steering: signed_byte(steering * 100.),
        })
    }
}

/// Last sound parameters successfully queued for one admitted listener.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::udp::replication) struct Sound {
    /// Horizontal sound position, in world tiles.
    center: [f32; 2],
    /// Engine ordinal shared with ID 70.
    phase: u8,
    /// Most recent accepted mechanical state.
    wheels: Wheels,
}

/// Computes full and changed groups without accepting sound parameters from chat or scripts.
impl Sound {
    /// Returns an audible state for `car` unless its engine is idle.
    fn active(car: &Sedan) -> Option<Self> {
        let phase = match car.engine {
            EngineState::Idle => return None,
            EngineState::Starting => 1,
            EngineState::StartingSuccess => 3,
            EngineState::Running => 5,
            EngineState::TurnedOff => 7,
        };
        Some(Self {
            center: car.position(),
            phase,
            wheels: car.wheels,
        })
    }

    /// Checks the engine-only square of audibility around `position`.
    fn audible(self, position: [f32; 3]) -> bool {
        self.center
            .into_iter()
            .zip(position)
            .all(|(source, listener)| (source - listener).abs() <= 200.)
    }

    /// Builds the initial record for `id`, or just differences from `old`.
    ///
    /// # Errors
    ///
    /// Rejects invalid registry fields or a malformed field group.
    fn report(self, id: VehicleId, old: Option<Self>) -> Result<Body, Error> {
        let [x, y] = self.center;
        let Wheels {
            rpm,
            speed,
            gear,
            skid,
            steering,
        } = self.wheels;
        let Some(last) = old else {
            return reference::encode(
                84,
                Direction::Server,
                &[
                    I16(id.0),
                    Utf("Base.CarNormal"),
                    F32(x),
                    F32(y),
                    F32(0.),
                    U8(self.phase),
                    U16(4),
                    I16(rpm),
                    I8(speed),
                    I8(gear),
                    I8(100),
                    I8(100),
                    Utf(""),
                    I8(0),
                    I8(skid),
                    I8(steering),
                    U8(0),
                ],
            )
            .map(Body::from)
            .map_err(|_| Error::Field);
        };
        let mut fields = Vec::with_capacity(11);
        fields.extend([I16(id.0), U16(0)]);
        let mut mask = 0;
        if self.center != last.center {
            mask |= 2;
            fields.extend([F32(x), F32(y), F32(0.)]);
        }
        for (bit, changed, value) in [
            (4, self.phase != last.phase, U8(self.phase)),
            (16, rpm != last.wheels.rpm, I16(rpm)),
            (32, speed != last.wheels.speed, I8(speed)),
            (64, gear != last.wheels.gear, I8(gear)),
            (1024, skid != last.wheels.skid, I8(skid)),
            (2048, steering != last.wheels.steering, I8(steering)),
        ] {
            if changed {
                mask |= bit;
                fields.push(value);
            }
        }
        fields[1] = U16(mask);
        reference::encode(86, Direction::Server, &fields)
            .map(Body::from)
            .map_err(|_| Error::Field)
    }
}

/// Listener state belongs to the session generation, independent of graphical visibility.
impl Hub {
    /// Queues a reliable sound change at most once per listener this tick.
    ///
    /// A full effects mailbox preserves the old baseline. A subsequent tick
    /// retries only the difference to the latest state.
    pub(in crate::udp) fn publish_car_sound(&mut self) {
        let Some(car) = &self.sedan else {
            return;
        };
        let current = Sound::active(car);
        let mut previous = None;
        for viewer in self.members.values_mut() {
            if viewer.changes.is_none() {
                continue;
            }
            let next = current.filter(|new| new.audible(viewer.position));
            if next == viewer.car_sound || viewer.mailbox.effects_tx.capacity() == 0 {
                continue;
            }
            let baseline = viewer.car_sound;
            let body = match &previous {
                Some((old, body)) if *old == (baseline, next) => Body::clone(body),
                _ => {
                    let result = match next {
                        None => reference::encode(85, Direction::Server, &[I16(car.id().0)])
                            .map(Into::into)
                            .map_err(|_| Error::Field),
                        Some(sound) => sound.report(car.id(), baseline),
                    };
                    let Ok(body) = result else {
                        tracing::error!(vehicle_id = car.id().0, "could not encode vehicle sound");
                        return;
                    };
                    previous = Some(((baseline, next), body.clone()));
                    body
                }
            };
            let notice = super::super::Notice {
                body,
                mode: Mode::Reliable,
                subject: None,
            };
            if viewer.mailbox.effects_tx.try_send(notice).is_ok() {
                viewer.car_sound = next;
            } else {
                tracing::trace!(
                    vehicle_id = car.id().0,
                    "deferring engine sound for unavailable listener"
                );
            }
        }
    }
}
