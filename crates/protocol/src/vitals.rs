//! Server snapshots of player health, movement modifiers, statistics and experience.
//!
//! Decode only complete game envelopes after RakNet reassembly. These snapshots
//! describe server state. They grant no authority to a client to change it.
//!
//! # Examples
//!
//! ```
//! use protocol::{connected::OnlineId, vitals::{Error, Snapshot, State}};
//! let report = Snapshot { player: OnlineId(4), state: State::Health([100.0; 17]) };
//! let body = report.encode()?;
//! assert_eq!(&body[..5], &[0x86, 0, 169, 0, 4]);
//! assert_eq!(Snapshot::decode(&body)?, report);
//! # Ok::<(), Error>(())
//! ```
mod damage;
mod progression;
mod wire;

use crate::connected::OnlineId;
use wire::{Reader, Writer};

/// Public fields of full and partial damage snapshots. See the [module example](crate::vitals).
pub use damage::{Bandage, Damage, MainFields, Part};
/// Experience, selected player fields and exercise history. See [`Xp`].
pub use progression::{Fields, Fitness, Xp};

/// A malformed or unsupported player snapshot. See the [module example](crate::vitals).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// An incomplete, excessive or inconsistent field or message size.
    #[error("invalid player snapshot length")]
    Length,
    /// Invalid identity, boolean, numeric field or dictionary key.
    #[error("invalid player snapshot field")]
    Field,
    /// An unsupported envelope, mask or optional branch.
    #[error("unsupported player snapshot variant")]
    Unsupported,
}

/// Server observations associated with one online player. See the [module example](crate::vitals).
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// Player identified by the server, in the range 0 through 1023.
    pub player: OnlineId,
    /// Complete state carried by this message.
    pub state: State,
}

/// Captured server message variants. See the [module example](crate::vitals).
///
/// Floats must be finite. Statistics use the game's ordered stat list.
/// Anatomy follows left then right hand, forearm, upper arm, upper and lower
/// torso, head, neck, groin, left then right thigh, shin and foot.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Game ID 27, a selected subset of the 24 ordered statistics.
    StatsDelta {
        /// Observed or script-selected mask for one, six or seven fields.
        mask: u32,
        /// One float per selected statistic, in ascending bit order.
        values: Vec<f32>,
    },
    /// Game ID 28, selected lists, body fields or fitness history.
    Fields(
        /// Values selected by one supported mask.
        Fields,
    ),
    /// Game ID 167, a complete body and thermal report.
    Damage(
        /// The large body state is allocated only for this message.
        Box<Damage>,
    ),
    /// Game ID 168, full stat readings with nutrition and general body fields.
    Stats {
        /// Values in Build 42.23.0 CharacterStat order.
        stats: [f32; 24],
        /// Calories, proteins, lipids, carbohydrates and weight in kg.
        nutrition: [f32; 5],
        /// Time since the player's last smoke in game units.
        time_since_last_smoke: f32,
        /// General body status.
        main: MainFields,
    },
    /// Game ID 169, one health percentage per body part.
    Health(
        /// Values from zero through 100 inclusive in anatomy order.
        [f32; 17],
    ),
    /// Game ID 170, modifiers used to animate movement.
    Injuries(
        /// Idle speed, strafe speed, walking injury, walk speed and run speed.
        [f32; 5],
    ),
    /// Game ID 171, current medication effects and their deltas.
    Effects {
        /// Sleeping tablet effect and delta. The effect may pass below zero.
        sleeping: [f32; 2],
        /// Nonnegative number of sleeping pills taken.
        pills: i32,
        /// Beta blocker effect and delta.
        beta: [f32; 2],
        /// Antidepressant effect and delta.
        depression: [f32; 2],
        /// Pain relief effect and delta.
        pain: [f32; 2],
    },
    /// Game ID 172, the version-253 experience record.
    Xp(
        /// Independently ordered perk XP and levels.
        Xp,
    ),
}

/// Returns the number of ordered values selected by `mask`.
///
/// # Errors
///
/// Rejects masks outside the three observed updates and the treatment script.
fn stat_count(mask: u32) -> Result<usize, Error> {
    match mask {
        8 | 0x100 => Ok(1),
        0xa1098 => Ok(6),
        0xa029a => Ok(7),
        _ => Err(Error::Unsupported),
    }
}

/// Whole-envelope conversions for the observed server-to-client packets.
impl Snapshot {
    /// Decodes `body` into owned values. See the [module example](crate::vitals).
    ///
    /// The local envelope limit is 32 KiB. No input slices are retained.
    ///
    /// # Errors
    ///
    /// Rejects unrecognized messages, unsupported branches, missing or extra
    /// bytes, invalid identities, counts, flags, numbers and malformed UTF-8.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        if body.len() > 32768 {
            return Err(Error::Length);
        }
        let mut r = Reader(body);
        let [0x86, 0, id] = r.take()? else {
            return Err(Error::Unsupported);
        };
        let player = OnlineId(i16::from_be_bytes(r.take()?));
        let state = match id {
            27 => {
                let mask = u32::from_be_bytes(r.take()?);
                let values = (0..stat_count(mask)?)
                    .map(|_| r.float())
                    .collect::<Result<_, _>>()?;
                State::StatsDelta { mask, values }
            }
            28 => State::Fields(Fields::read(&mut r)?),
            167 => State::Damage(Box::new(Damage::read(&mut r)?)),
            168 => State::Stats {
                stats: r.floats()?,
                nutrition: r.floats()?,
                time_since_last_smoke: r.float()?,
                main: MainFields::read(&mut r)?,
            },
            169 => State::Health(r.floats()?),
            170 => State::Injuries(r.floats()?),
            171 => State::Effects {
                sleeping: r.floats()?,
                pills: r.int()?,
                beta: r.floats()?,
                depression: r.floats()?,
                pain: r.floats()?,
            },
            172 => State::Xp(Xp::read(&mut r)?),
            _ => return Err(Error::Unsupported),
        };
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        let result = Self { player, state };
        result.validate()?;
        Ok(result)
    }

    /// Builds one owned game envelope from verified state for reliable delivery.
    ///
    /// IDs 27 and 28 are unordered. For IDs 167 through 172 the observed
    /// channels are respectively 10, 12, 14, 9, 13 and 11. See the
    /// [module example](crate::vitals).
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable or unsupported fields, invalid online IDs,
    /// nonfinite numbers and invalid state. No partial envelope is returned.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let mut w = Writer(Vec::new());
        let id = match &self.state {
            State::StatsDelta { .. } => 27,
            State::Fields(_) => 28,
            State::Damage(_) => 167,
            State::Stats { .. } => 168,
            State::Health(_) => 169,
            State::Injuries(_) => 170,
            State::Effects { .. } => 171,
            State::Xp(_) => 172,
        };
        w.0.extend([0x86, 0, id]);
        w.0.extend(self.player.0.to_be_bytes());
        match &self.state {
            State::StatsDelta { mask, values } => {
                w.0.extend(mask.to_be_bytes());
                w.floats(values)?;
            }
            State::Fields(fields) => fields.write(&mut w)?,
            State::Damage(damage) => damage.write(&mut w)?,
            State::Stats {
                stats,
                nutrition,
                time_since_last_smoke,
                main,
            } => {
                w.floats(stats)?;
                w.floats(nutrition)?;
                w.float(*time_since_last_smoke)?;
                main.write(&mut w)?;
            }
            State::Health(values) => w.floats(values)?,
            State::Injuries(values) => w.floats(values)?,
            State::Effects {
                sleeping,
                pills,
                beta,
                depression,
                pain,
            } => {
                w.floats(sleeping)?;
                w.int(*pills);
                w.floats(beta)?;
                w.floats(depression)?;
                w.floats(pain)?;
            }
            State::Xp(xp) => xp.write(&mut w)?,
        }
        Ok(w.0)
    }

    /// Checks invariants shared by both directions of conversion.
    ///
    /// # Errors
    ///
    /// Rejects invalid IDs, inconsistent masks, percentages outside 0–100,
    /// negative pill counts and unsupported nested states.
    fn validate(&self) -> Result<(), Error> {
        if !(0..1024).contains(&self.player.0) {
            return Err(Error::Field);
        }
        match &self.state {
            State::StatsDelta { mask, values } if values.len() != stat_count(*mask)? => {
                Err(Error::Length)
            }
            State::Health(values) if values.iter().any(|v| !(0.0..=100.0).contains(v)) => {
                Err(Error::Field)
            }
            State::Effects { pills, .. } if *pills < 0 => Err(Error::Field),
            State::Fields(Fields::Fitness(f)) => f.validate(),
            State::Xp(xp) => xp.validate(),
            State::Damage(damage) => damage.validate(),
            _ => Ok(()),
        }
    }
}
