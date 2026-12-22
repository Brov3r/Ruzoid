//! Tagged damage reports for a consented medical inspection.
//!
//! The caller verifies the two session generations and their active consent
//! before producing any report. Missing fields preserve the previous values.
//!
//! # Examples
//!
//! ```
//! use protocol::{connected::OnlineId, objects::inspection::{Part, update}};
//! let arm = Part { index: 2, health: Some(95.0), ..Part::default() };
//! let packet = update(OnlineId(0), OnlineId(4), None, &[arm])?;
//! assert_eq!(packet.len(), 17);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use super::{Error, OnlineId, Writer};

/// Overall damage summary included independently of part changes. See [update].
#[derive(Clone, Copy)]
pub struct Summary {
    /// Overall health percentage.
    pub health: f32,
    /// Pain moodle level.
    pub pain: u8,
    /// Whether apparent infection is simulated.
    pub fake_infection: bool,
    /// Zombie infection statistic.
    pub infection: f32,
}

/// Changes to one part, borrowing item names for `'a`. See [the example](crate::objects::inspection).
#[derive(Clone, Copy, Default)]
pub struct Part<'a> {
    /// Body part index from zero through sixteen.
    pub index: u8,
    /// Replacement health percentage.
    pub health: Option<f32>,
    /// Whether a bandage is present.
    pub bandaged: Option<bool>,
    /// Whether the part has a scratch.
    pub scratched: Option<bool>,
    /// Remaining bandage life.
    pub bandage_life: Option<f32>,
    /// Scratch timer from the authoritative simulation.
    pub scratch_time: Option<f32>,
    /// Wound infection level.
    pub infection: Option<f32>,
    /// Whether this wound is infected.
    pub infected: Option<bool>,
    /// Bandage type, with an empty string clearing the old value.
    pub bandage: Option<&'a str>,
    /// Whether bandaging can grant experience.
    pub bandage_xp: Option<bool>,
    /// Splint item, with an empty string clearing the old value.
    pub splint: Option<&'a str>,
}

/// Appends a finite `value` to `w` as one big-endian float.
///
/// # Errors
///
/// Rejects NaN and infinity.
fn number(w: &mut Writer, value: f32) -> Result<(), Error> {
    if !value.is_finite() {
        return Err(Error::Field);
    }
    w.0.extend(value.to_be_bytes());
    Ok(())
}

/// Serializes a single nonempty tagged part.
impl Part<'_> {
    /// Appends the changed fields to `w` in the observed order.
    ///
    /// # Errors
    ///
    /// Rejects empty changes, nonfinite values, invalid health and names
    /// over 256 bytes. Discard `w` on any error.
    fn write(self, w: &mut Writer) -> Result<(), Error> {
        w.0.extend([64, self.index]);
        let start = w.0.len();
        if let Some(value) = self.health {
            if !(0.0..=100.0).contains(&value) {
                return Err(Error::Field);
            }
            w.0.push(1);
            number(w, value)?;
        }
        for (tag, flag) in [(2, self.bandaged), (7, self.scratched)] {
            if let Some(value) = flag {
                w.0.extend([tag, u8::from(value)]);
            }
        }
        for (tag, field) in [
            (12, self.bandage_life),
            (13, self.scratch_time),
            (16, self.infection),
        ] {
            if let Some(value) = field {
                w.0.push(tag);
                number(w, value)?;
            }
        }
        if let Some(value) = self.infected {
            w.0.extend([17, u8::from(value)]);
        }
        if let Some(value) = self.bandage {
            item(w, 24, value)?;
        }
        if let Some(value) = self.bandage_xp {
            w.0.extend([25, u8::from(value)]);
        }
        if let Some(value) = self.splint {
            item(w, 35, value)?;
        }
        if w.0.len() == start {
            return Err(Error::Field);
        }
        w.0.push(65);
        Ok(())
    }
}

/// Appends the item `tag` and UTF `name` to `w`.
///
/// # Errors
///
/// Rejects control characters and names beyond 256 bytes.
fn item(w: &mut Writer, tag: u8, name: &str) -> Result<(), Error> {
    if name.len() > 256 || name.chars().any(char::is_control) {
        return Err(Error::Field);
    }
    w.0.push(tag);
    w.utf(name)
}

/// Builds a report from `subject` for `requester`. See [the example](crate::objects::inspection).
///
/// Supply the optional overall `summary` and changed `parts` in display order.
/// Only one record per body part is allowed.
///
/// # Errors
///
/// Rejects invalid or identical IDs, empty reports or parts, repeated or
/// invalid indices, nonfinite statistics, out-of-range health or invalid item names.
pub fn update(
    requester: OnlineId,
    subject: OnlineId,
    summary: Option<Summary>,
    parts: &[Part<'_>],
) -> Result<Vec<u8>, Error> {
    if !(0..=1023).contains(&requester.0)
        || !(0..=1023).contains(&subject.0)
        || requester == subject
    {
        return Err(Error::Index);
    }
    if parts.len() > 17 || (parts.is_empty() && summary.is_none()) {
        return Err(Error::Length);
    }
    let mut w = Writer(vec![0x86, 0, 24, 2]);
    w.0.extend(requester.0.to_be_bytes());
    w.0.extend(subject.0.to_be_bytes());
    if let Some(state) = summary {
        if !(0.0..=100.0).contains(&state.health) {
            return Err(Error::Field);
        }
        w.0.push(50);
        number(&mut w, state.health)?;
        w.0.extend([state.pain, u8::from(state.fake_infection)]);
        number(&mut w, state.infection)?;
    }
    let mut seen = 0_u32;
    for part in parts {
        if part.index >= 17 || seen & (1 << part.index) != 0 {
            return Err(Error::Index);
        }
        seen |= 1 << part.index;
        part.write(&mut w)?;
    }
    w.0.push(65);
    Ok(w.0)
}
