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

/// A dressing with its saved life and script type. See [`Damage`].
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
    /// Reads the 17 parts shared by a full damage snapshot and a saved profile.
    ///
    /// # Errors
    ///
    /// Rejects truncated, malformed or unsupported records in `r`.
    fn read_all(r: &mut Reader<'_>) -> Result<[Self; 17], Error> {
        let mut parts = Vec::with_capacity(17);
        for _ in 0..17 {
            parts.push(Self::read(r)?);
        }
        parts.try_into().map_err(|_| Error::Length)
    }

    /// Consumes the profile's supported body records from the start of `input`.
    ///
    /// Accepts healthy parts, individual health losses, the captured scratch
    /// and dressing fields, and glass injuries with or without a rag.
    ///
    /// # Errors
    ///
    /// Rejects unsupported injuries or invalid health without advancing `input`.
    pub(crate) fn saved(input: &mut &[u8]) -> Result<Box<[Self; 17]>, Error> {
        let mut reader = Reader(input);
        let parts = Box::new(Self::read_all(&mut reader)?);
        Damage::validate_parts(&parts)?;
        for (index, part) in parts.iter().enumerate() {
            let [cut, bite, _] = part.injuries;
            let [cut_time, bite_time, scratch, bleeding, alcohol, pain, deep] = part.symptoms;
            let glass = part.glass_injury(index);
            if cut
                || bite
                || [cut_time, bite_time, alcohol, pain] != [0.0; 4]
                || (!glass
                    && (part.conditions != [false; 4]
                        || bleeding != 0.0
                        || deep != 0.0
                        || part.stitches[0]))
                || !(0.0..=100.0).contains(&scratch)
                || part.infection.is_some_and(|level| level <= 0.0)
                || part.stitches[2]
                || part.stitch_time != 0.0
                || part.treatment_xp != [true; 2]
                || part.fracture_time != 0.0
                || part.bullet
                || part.burn_time != 0.0
                || part.wash_required
                || part.last_wash != 0.0
                || part.treatment != [0.0; 6]
            {
                return Err(Error::Unsupported);
            }
        }
        *input = reader.0;
        Ok(parts)
    }

    /// Returns whether `index` contains a covered or exposed glass injury.
    ///
    /// Scratch and shard records use distinct flags and wound timers.
    fn glass_injury(&self, index: usize) -> bool {
        let [_, _, scratch, bleeding, _, _, deep] = self.symptoms;
        let shard = self.stitches[0];
        let limb = match index {
            0 | 1 if self.health == 90.0 => 0.2,
            2 | 3 if self.health == 90.0 => 0.3,
            15 | 16 if shard && self.health == 100.0 => 0.2,
            _ => return false,
        };
        let flags = match &self.bandage {
            Some(band) => {
                band.kind == "Base.RippedSheets"
                    && (2.5..13.0).contains(&band.life)
                    && self.injuries == [false; 3]
                    && self.conditions == [false; 4]
                    && !self.stitches[1]
            }
            None => {
                self.conditions == [true, shard, false, false]
                    && self.injuries == [false, false, !shard]
            }
        };
        flags
            && !self.stitches[2]
            && self.infection.is_none()
            && if shard {
                scratch == 0.0
                    && (11.0..32.0).contains(&deep)
                    && ((deep * 0.7 + 5.0) * limb..(deep + 10.0) * limb).contains(&bleeding)
            } else {
                deep == 0.0
                    && ((5.0..10.0).contains(&scratch) || (12.0..30.0).contains(&scratch))
                    && (scratch * 0.3 * limb..scratch * 0.6 * limb).contains(&bleeding)
            }
    }

    /// Checks the spent experience gate at `index`, even after rag removal.
    pub(crate) fn treated(&self, index: usize) -> bool {
        !self.stitches[1] && self.glass_injury(index)
    }

    /// Exposes the retained injury at `index` without restoring experience eligibility.
    ///
    /// # Errors
    ///
    /// Rejects missing or depleted dressings and unsupported wounds.
    pub(crate) fn uncover(&mut self, index: usize) -> Result<(), Error> {
        if self.bandage.is_none() || !self.treated(index) {
            return Err(Error::Field);
        }
        self.bandage = None;
        self.conditions[0] = self.symptoms[3] > 0.0;
        self.conditions[1] = self.symptoms[6] > 0.0;
        self.injuries[2] = self.symptoms[2] > 0.0;
        Ok(())
    }

    /// Stages a clean rag with the server-selected `life` on a bleeding limb at `index`.
    ///
    /// # Errors
    ///
    /// Rejects an inactive wound, a previous dressing or an invalid lifetime.
    pub(crate) fn dress(&mut self, index: usize, life: f32) -> Result<(), Error> {
        if self.bandage.is_some() || !self.glass_injury(index) || !(2.5..13.0).contains(&life) {
            return Err(Error::Field);
        }
        self.conditions = [false; 4];
        self.injuries = [false; 3];
        self.stitches[1] = false;
        self.bandage = Some(Bandage {
            life,
            kind: "Base.RippedSheets".into(),
        });
        Ok(())
    }

    /// Serializes the 17 validated `parts` before the general body fields.
    ///
    /// # Errors
    ///
    /// Rejects invalid percentages, treatments, text and nonfinite fields.
    pub(crate) fn serialize(parts: &[Self; 17]) -> Result<Vec<u8>, Error> {
        Damage::validate_parts(parts)?;
        let mut writer = Writer(Vec::with_capacity(17 * 93 + 84));
        for part in parts {
            part.write(&mut writer)?;
        }
        Ok(writer.0)
    }

    /// Returns whether a full-health part can receive its first glass injury.
    ///
    /// Use only with verified [crate::character::Inventory::body_parts].
    /// See [crate::character::Inventory::with_window_wound] for an example.
    pub fn unwounded(&self) -> bool {
        self.health == 100.0
            && self.injuries == [false; 3]
            && self.conditions == [false; 4]
            && self.bandage.is_none()
            && self.infection.is_none()
            && self.symptoms == [0.0; 7]
            && self.stitches == [false, true, false]
    }

    /// Replaces one healthy part at `index` inside the verified saved `body`.
    ///
    /// # Errors
    ///
    /// Rejects invalid records or a change to the original block length.
    pub(crate) fn replace(&self, index: usize, body: &mut [u8]) -> Result<(), Error> {
        if !self.stitches[1] || !self.glass_injury(index) {
            return Err(Error::Field);
        }
        let mut reader = Reader(body);
        for _ in 0..index {
            Self::read(&mut reader)?;
        }
        let start = body.len() - reader.0.len();
        if !Self::read(&mut reader)?.unwounded() {
            return Err(Error::Field);
        }
        let end = body.len() - reader.0.len();
        let slot = body.get_mut(start..end).ok_or(Error::Length)?;
        let mut writer = Writer(Vec::with_capacity(slot.len()));
        self.write(&mut writer)?;
        if slot.len() != writer.0.len() {
            return Err(Error::Length);
        }
        slot.copy_from_slice(&writer.0);
        Ok(())
    }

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
/// infection, and clean rag dressings on glass injuries.
/// See the [module example](crate::vitals) for packet framing.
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
        if self.max_weight < 0 {
            return Err(Error::Field);
        }
        Self::validate_parts(&self.parts)
    }

    /// Checks the shared conditional layout of the 17 saved or network `parts`.
    ///
    /// # Errors
    ///
    /// Rejects invalid percentages or unsupported infection and dressing combinations.
    fn validate_parts(parts: &[Part; 17]) -> Result<(), Error> {
        if parts.iter().any(|p| !(0.0..=100.0).contains(&p.health)) {
            return Err(Error::Field);
        }
        let infections = parts.iter().filter(|p| p.infection.is_some()).count();
        if infections > 4
            || parts.iter().enumerate().any(|(i, p)| {
                p.bandage.is_some() && !p.treated(i) && (infections != 1 || p.infection.is_none())
            })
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
        Self::body(r, max_weight, corpse_sickness)
    }

    /// Restores a validated saved `body` for the supplied `max_weight` without corpse exposure.
    ///
    /// # Errors
    ///
    /// Rejects malformed body or thermal fields and trailing data.
    pub(crate) fn saved(body: &[u8], max_weight: i32) -> Result<Self, Error> {
        let mut reader = Reader(body);
        let damage = Self::body(&mut reader, max_weight, 0.0)?;
        if !reader.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(damage)
    }

    /// Reads the body from `r` with the supplied `max_weight` and `corpse_sickness`.
    ///
    /// # Errors
    ///
    /// Rejects malformed parts, missing thermoregulation or incorrect node order.
    fn body(r: &mut Reader<'_>, max_weight: i32, corpse_sickness: f32) -> Result<Self, Error> {
        let parts = Part::read_all(r)?;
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
            parts,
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
