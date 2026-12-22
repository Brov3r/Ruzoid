//! Body fields, injury records and thermal readings for Build 42.23.0.
use super::{Error, Reader, Writer};

/// Common 38-byte body state in IDs 28, 167 and 168. See the [module example](crate::vitals).
#[derive(Debug, Clone, PartialEq)]
pub struct MainFields {
    /// Current susceptibility to a cold.
    pub catch_cold: f32,
    /// Whether a cold is active.
    pub has_cold: bool,
    /// Intensity of the cold.
    pub cold_strength: f32,
    /// Time until the next sneeze or cough in game units.
    pub cough_timer: i32,
    /// Whether fake infection is diminishing.
    pub reduce_fake_infection: bool,
    /// Food health timer, pain and cold reductions, infection time, mortality duration and cold damage stage.
    pub recovery: [f32; 6],
}

/// Shared conversion of the general body fields.
impl MainFields {
    /// Consumes the full block from `r`.
    ///
    /// # Errors
    ///
    /// Rejects missing fields, invalid flags and nonfinite values.
    pub(super) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            catch_cold: r.float()?,
            has_cold: r.flag()?,
            cold_strength: r.float()?,
            cough_timer: r.int()?,
            reduce_fake_infection: r.flag()?,
            recovery: r.floats()?,
        })
    }

    /// Appends the full block to `w`.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite readings.
    pub(super) fn write(&self, w: &mut Writer) -> Result<(), Error> {
        w.float(self.catch_cold)?;
        w.flag(self.has_cold);
        w.float(self.cold_strength)?;
        w.int(self.cough_timer);
        w.flag(self.reduce_fake_infection);
        w.floats(&self.recovery)
    }
}

/// A dressing on an infected body part. See [`Damage`].
#[derive(Debug, Clone, PartialEq)]
pub struct Bandage {
    /// Remaining bandage life in game units.
    pub life: f32,
    /// Short bandage type label, stored separately from its life.
    pub kind: String,
}

/// Measurements for one body part in a full [`Damage`] snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Cut, bite and scratch flags.
    pub injuries: [bool; 3],
    /// Present only on the captured bandaged branch.
    pub bandage: Option<Bandage>,
    /// Bleeding, deep wound, fake infection and infection flags.
    pub conditions: [bool; 4],
    /// Health percentage from zero through 100.
    pub health: f32,
    /// Wound infection level, independent of the general infection flags.
    pub infection: Option<f32>,
    /// Cut, bite, scratch and bleeding times, alcohol level, added pain and deep wound time.
    pub symptoms: [f32; 7],
    /// Glass, bandage XP and stitched flags.
    pub stitches: [bool; 3],
    /// Current stitch timer.
    pub stitch_time: f32,
    /// Stitch and splint XP flags.
    pub treatment_xp: [bool; 2],
    /// Current fracture timer.
    pub fracture_time: f32,
    /// Whether a bullet is present.
    pub bullet: bool,
    /// Current burn timer.
    pub burn_time: f32,
    /// Whether the burn needs washing.
    pub wash_required: bool,
    /// Last time the burn was washed.
    pub last_wash: f32,
    /// Repeated cut time, wetness, stiffness, comfrey, garlic and plantain factors.
    pub treatment: [f32; 6],
}

/// Serialization of conditional injury measurements.
impl Part {
    /// Reads one bounded record from `r`.
    ///
    /// # Errors
    ///
    /// Rejects unsupported splints, invalid flags, malformed bandage names,
    /// truncated records and nonfinite readings.
    fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let injuries = [r.flag()?, r.flag()?, r.flag()?];
        let bandaged = r.flag()?;
        let conditions = [r.flag()?, r.flag()?, r.flag()?, r.flag()?];
        let health = r.float()?;
        let life = bandaged.then(|| r.float()).transpose()?;
        let infection = r.flag()?.then(|| r.float()).transpose()?;
        let symptoms = r.floats()?;
        let stitches = [r.flag()?, r.flag()?, r.flag()?];
        let stitch_time = r.float()?;
        let treatment_xp = [r.flag()?, r.flag()?];
        let fracture_time = r.float()?;
        if r.flag()? {
            return Err(Error::Unsupported);
        }
        let bullet = r.flag()?;
        let burn_time = r.float()?;
        let wash_required = r.flag()?;
        let last_wash = r.float()?;
        if r.take()? != [0; 2] {
            return Err(Error::Unsupported);
        }
        let bandage = if let Some(life) = life {
            Some(Bandage {
                life,
                kind: r.name()?,
            })
        } else {
            if r.take()? != [0; 2] {
                return Err(Error::Unsupported);
            }
            None
        };
        Ok(Self {
            injuries,
            bandage,
            conditions,
            health,
            infection,
            symptoms,
            stitches,
            stitch_time,
            treatment_xp,
            fracture_time,
            bullet,
            burn_time,
            wash_required,
            last_wash,
            treatment: r.floats()?,
        })
    }

    /// Appends the part and its optional wound and bandage fields to `w`.
    ///
    /// # Errors
    ///
    /// Rejects invalid labels or nonfinite measurements.
    fn write(&self, w: &mut Writer) -> Result<(), Error> {
        w.0.extend(self.injuries.map(u8::from));
        w.flag(self.bandage.is_some());
        w.0.extend(self.conditions.map(u8::from));
        w.float(self.health)?;
        if let Some(band) = &self.bandage {
            w.float(band.life)?;
        }
        w.flag(self.infection.is_some());
        if let Some(level) = self.infection {
            w.float(level)?;
        }
        w.floats(&self.symptoms)?;
        w.0.extend(self.stitches.map(u8::from));
        w.float(self.stitch_time)?;
        w.0.extend(self.treatment_xp.map(u8::from));
        w.float(self.fracture_time)?;
        w.flag(false); // The observed body parts have no splint.
        w.flag(self.bullet);
        w.float(self.burn_time)?;
        w.flag(self.wash_required);
        w.float(self.last_wash)?;
        w.0.extend([0; 2]); // Empty splint label.
        if let Some(band) = &self.bandage {
            w.name(&band.kind)?;
        } else {
            w.0.extend([0; 2]);
        }
        w.floats(&self.treatment)
    }
}

/// Full injury and thermal readings for one [`super::Snapshot`].
///
/// The codec supports up to four wound infections or a single bandaged
/// infection. See the [module example](crate::vitals) for packet framing.
#[derive(Debug, Clone, PartialEq)]
pub struct Damage {
    /// Nonnegative maximum carry weight.
    pub max_weight: i32,
    /// Current corpse sickness rate.
    pub corpse_sickness: f32,
    /// Individual records in the same order as [`super::State::Health`].
    pub parts: [Part; 17],
    /// Global health and infection timers.
    pub main: MainFields,
    /// Set point, metabolic rate, actual rate, target, body and core heat deltas,
    /// thermal damage, damage counter and duration.
    pub thermal: [f32; 9],
    /// One row per body part with internal and skin temperature, heat delta,
    /// primary and secondary deltas, insulation, wind resistance and two wetness readings.
    pub nodes: [[f32; 9]; 17],
}

/// Conversions for the observed full-body snapshots.
impl Damage {
    /// Checks percentages, weight and the conditional layout of the supported parts.
    ///
    /// # Errors
    ///
    /// Rejects invalid health, negative weight and unsupported combinations of injuries.
    pub(super) fn validate(&self) -> Result<(), Error> {
        if self.max_weight < 0
            || self
                .parts
                .iter()
                .any(|p| !(0.0..=100.0).contains(&p.health))
        {
            return Err(Error::Field);
        }
        let infections = self.parts.iter().filter(|p| p.infection.is_some()).count();
        if infections > 4
            || self
                .parts
                .iter()
                .any(|p| p.bandage.is_some() && (infections != 1 || p.infection.is_none()))
        {
            return Err(Error::Unsupported);
        }
        Ok(())
    }

    /// Consumes all 17 parts and thermal nodes from `r`.
    ///
    /// # Errors
    ///
    /// Rejects malformed body data, missing thermoregulation, invalid node
    /// counts and thermal indices outside the observed order.
    pub(super) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        if !(2348..=2484).contains(&r.0.len()) {
            return Err(Error::Length);
        }
        let max_weight = r.int()?;
        let corpse_sickness = r.float()?;
        let mut parts = Vec::with_capacity(17);
        for _ in 0..17 {
            parts.push(Part::read(r)?);
        }
        let main = MainFields::read(r)?;
        if !r.flag()? {
            return Err(Error::Unsupported);
        }
        let thermal = r.floats()?;
        if r.int()? != 17 {
            return Err(Error::Length);
        }
        let mut nodes = [[0.0; 9]; 17];
        for (index, node) in (0..17).zip(&mut nodes) {
            if r.int()? != index {
                return Err(Error::Field);
            }
            *node = r.floats()?;
        }
        Ok(Self {
            max_weight,
            corpse_sickness,
            parts: parts.try_into().map_err(|_| Error::Length)?,
            main,
            thermal,
            nodes,
        })
    }

    /// Writes all parts and a present thermoregulator to `w`.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable part fields and nonfinite thermal values.
    pub(super) fn write(&self, w: &mut Writer) -> Result<(), Error> {
        w.int(self.max_weight);
        w.float(self.corpse_sickness)?;
        for part in &self.parts {
            part.write(w)?;
        }
        self.main.write(w)?;
        w.flag(true);
        w.floats(&self.thermal)?;
        w.int(17);
        for (index, node) in (0..17).zip(&self.nodes) {
            w.int(index);
            w.floats(node)?;
        }
        Ok(())
    }
}
