//! Validate the first aid changes retained by a version-253 player profile.

use super::{Body, Error, Save};
use crate::vitals::{Part, Xp};

/// Counts treated glass wounds in `parts`, whether covered or exposed.
fn count(parts: &[Part; 17]) -> usize {
    parts
        .iter()
        .enumerate()
        .filter(|(index, part)| part.treated(*index))
        .count()
}

/// Returns clamped panic for a `hemophobic` survivor after this many `treatments`.
fn panic_level(hemophobic: bool, treatments: usize) -> f32 {
    match (hemophobic, treatments) {
        (false, _) | (_, 0) => 0.0,
        (true, 1) => 50.0,
        _ => 100.0,
    }
}

/// Checks saved `stats` against the `hemophobic` trait and returns treated limb count.
///
/// The first dressing adds 50. Exposing its wound adds another 50, but
/// replacing the dressing does not record how many times it was changed.
///
/// # Errors
///
/// Rejects unrelated stat changes or panic inconsistent with the saved `parts`.
pub(super) fn check_stats(
    stats: &[u8],
    parts: &[Part; 17],
    hemophobic: bool,
) -> Result<usize, Error> {
    let treated = count(parts);
    let uncovered = parts
        .iter()
        .enumerate()
        .any(|(index, part)| part.bandage.is_none() && part.treated(index));
    let minimum = treated + usize::from(uncovered);
    let mut expected = Save::default();
    expected.stats(panic_level(hemophobic, minimum));
    if expected.0 != stats && hemophobic && minimum == 1 {
        expected.0.clear();
        expected.stats(100.0);
    }
    if expected.0 != stats {
        return Err(Error::Field);
    }
    Ok(treated)
}

/// Returns the saved Doctor level in `xp`, zero for an untrained player.
fn doctor(xp: &Xp) -> i32 {
    xp.levels
        .iter()
        .find_map(|(name, level)| (name == "Doctor").then_some(*level))
        .unwrap_or(0)
}

/// Validates the server-selected rag `life` against the saved skill in `xp`.
///
/// # Errors
///
/// Rejects invalid skill levels, nonfinite or impossible lifetimes.
fn validate_life(xp: &Xp, life: f32) -> Result<(), Error> {
    let scale = f32::from(u8::try_from(doctor(xp)).map_err(|_| Error::Field)?) + 1.0;
    if (2.0 + scale * 0.5..2.0 + scale).contains(&life) {
        Ok(())
    } else {
        Err(Error::Field)
    }
}

/// Awards one dressing's practice to `xp` without changing unrelated skills.
///
/// Six eligible parts cannot yield a level from an initial grant.
fn practice(xp: &mut Xp) {
    let mut factor = match doctor(xp) {
        0 => 0.25,
        1 => 1.0,
        2 => 1.33,
        10 => return,
        _ => 1.66,
    };
    for name in &xp.traits {
        match name.as_str() {
            "base:fastlearner" => factor *= 1.3,
            "base:slowlearner" => factor *= 0.7,
            _ => {}
        }
    }
    let gain = 5.0 * factor;
    if let Some((_, value)) = xp.experience.iter_mut().find(|(name, _)| name == "Doctor") {
        *value += gain;
    } else {
        xp.experience.push(("Doctor".to_owned(), gain));
    }
}

/// Reconstructs authorized experience from `initial` and the `treatments` in `parts`.
///
/// # Errors
///
/// Rejects inconsistent dressing lifetimes or invalid experience records.
pub(super) fn verified(
    initial: &[u8],
    parts: &[Part; 17],
    treatments: usize,
) -> Result<Vec<u8>, Error> {
    if treatments == 0 {
        return Ok(initial.to_vec());
    }
    let mut xp = Xp::from_record(initial).map_err(|_| Error::Field)?;
    for (index, part) in parts.iter().enumerate() {
        if part.treated(index) {
            if let Some(band) = &part.bandage {
                validate_life(&xp, band.life)?;
            }
            practice(&mut xp);
        }
    }
    xp.record().map_err(|_| Error::Field)
}

/// Changes only supported statistics, a single injury and earned Doctor XP.
impl Body {
    /// Applies a rag with `life` to `index`, or removes the dressing when absent.
    ///
    /// # Errors
    ///
    /// Discard this candidate on invalid experience, lifetime, wound or layout.
    pub(crate) fn change_dressing(&mut self, index: usize, life: Option<f32>) -> Result<(), Error> {
        let mut xp = Xp::from_record(&self.experience).map_err(|_| Error::Field)?;
        let treatments = count(&self.parts) + 1;
        let part = self.parts.get_mut(index).ok_or(Error::Index)?;
        if let Some(life) = life {
            validate_life(&xp, life)?;
            let eligible = part.stitches[1];
            part.dress(index, life).map_err(|_| Error::Field)?;
            if eligible {
                practice(&mut xp);
            }
        } else {
            part.uncover(index).map_err(|_| Error::Field)?;
        }
        let mut save = Save::default();
        save.stats(panic_level(
            xp.traits.iter().any(|name| name == "base:hemophobic"),
            treatments,
        ));
        let start = save.0.len();
        save.0
            .extend(Part::serialize(&self.parts).map_err(|_| Error::Field)?);
        save.thermal();
        self.damage = start..save.0.len();
        self.experience = xp.record().map_err(|_| Error::Field)?;
        save.0.extend_from_slice(&self.experience);
        self.before = save.0;
        Ok(())
    }
}
