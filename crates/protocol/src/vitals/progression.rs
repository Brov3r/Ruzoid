//! Version-253 perk records and the separate masked player fields.
use super::{Error, MainFields, Reader, Writer};

/// Owned traits and perk values in their independent transmission orders.
///
/// Each collection is limited to 64 unique names of at most 128 UTF-8 bytes.
/// The supported server form uses zero aggregate XP and levels and an empty
/// multiplier map. Entries can occur in just one of the two perk collections.
///
/// # Examples
///
/// ```
/// use protocol::{connected::OnlineId, vitals::{Error, Snapshot, State, Xp}};
/// let xp = Xp {
///     traits: vec![],
///     experience: vec![("Strength".into(), 37500.0), ("Fitness".into(), 37500.0)],
///     levels: vec![("Strength".into(), 5), ("Fitness".into(), 5)],
/// };
/// let report = Snapshot { player: OnlineId(4), state: State::Xp(xp) };
/// assert_eq!(report.encode()?.len(), 87);
/// # Ok::<(), Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Xp {
    /// Vanilla trait resource names with a `base:` prefix.
    pub traits: Vec<String>,
    /// Nonnegative, finite cumulative XP keyed by perk name.
    pub experience: Vec<(String, f32)>,
    /// Earned perk levels from zero through ten.
    pub levels: Vec<(String, i32)>,
}

/// Converts only observed server XP without active multipliers.
impl Xp {
    /// Decodes one complete version-253 experience `record` without an envelope.
    ///
    /// # Errors
    ///
    /// Rejects malformed or trailing fields and unsupported XP variants.
    pub(crate) fn from_record(record: &[u8]) -> Result<Self, Error> {
        let mut reader = Reader(record);
        let xp = Self::read(&mut reader)?;
        if !reader.0.is_empty() {
            return Err(Error::Length);
        }
        xp.validate()?;
        Ok(xp)
    }

    /// Builds the version-253 experience section without a message header.
    ///
    /// # Errors
    ///
    /// Rejects malformed or duplicate identifiers, invalid XP or excess entries.
    pub(crate) fn record(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let mut writer = Writer(Vec::new());
        self.write(&mut writer)?;
        Ok(writer.0)
    }

    /// Checks the bounded trait list and perk values.
    ///
    /// # Errors
    ///
    /// Rejects invalid trait names, duplicate traits, negative XP or impossible levels.
    pub(super) fn validate(&self) -> Result<(), Error> {
        if self.traits.len() > 64 {
            return Err(Error::Length);
        }
        let mut seen = std::collections::HashSet::new();
        for name in &self.traits {
            if name.len() > 128
                || !name
                    .strip_prefix("base:")
                    .is_some_and(|s| !s.trim().is_empty())
                || !seen.insert(name)
            {
                return Err(Error::Field);
            }
        }
        if self.experience.len() > 64 || self.levels.len() > 64 {
            return Err(Error::Length);
        }
        if self.experience.iter().any(|(_, v)| *v < 0.0)
            || self
                .levels
                .iter()
                .any(|(_, level)| !(0..=10).contains(level))
        {
            return Err(Error::Field);
        }
        Ok(())
    }

    /// Reads the server's trait, perk and level maps from `r`.
    ///
    /// # Errors
    ///
    /// Rejects malformed fields, nonzero aggregate counters and active multipliers.
    pub(super) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let count = usize::try_from(r.int()?).map_err(|_| Error::Length)?;
        if count > 64 || count > r.0.len() / 3 {
            return Err(Error::Length);
        }
        let traits = (0..count).map(|_| r.name()).collect::<Result<_, _>>()?;
        if r.take()? != [0; 12] {
            return Err(Error::Unsupported);
        }
        let experience = r.entries(Reader::float)?;
        let levels = r.entries(Reader::int)?;
        if r.int()? != 0 {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            traits,
            experience,
            levels,
        })
    }

    /// Appends validated trait, experience and level records to `w`.
    ///
    /// # Errors
    ///
    /// Rejects malformed identifiers and invalid or repeated perk entries.
    pub(super) fn write(&self, w: &mut Writer) -> Result<(), Error> {
        w.int(i32::try_from(self.traits.len()).map_err(|_| Error::Length)?);
        for name in &self.traits {
            w.name(name)?;
        }
        w.0.extend([0; 12]);
        w.entries(&self.experience, |w, v| w.float(*v))?;
        w.entries(&self.levels, |w, v| {
            w.int(*v);
            Ok(())
        })?;
        w.int(0);
        Ok(())
    }
}

/// One observed SyncPlayerFields selection. See the [module example](crate::vitals).
#[derive(Debug, Clone, PartialEq)]
pub enum Fields {
    /// Mask 7, no recipes, traits or already-read books.
    EmptyLists,
    /// Mask 8, general health and infection timers.
    Main(
        /// The same body fields as in a full stats update.
        MainFields,
    ),
    /// Mask 32, exercise history.
    Fitness(
        /// The observed stiffness and exercise maps.
        Fitness,
    ),
}

/// Exercise history carried independently of perk XP. See [`Fields`].
///
/// Each map preserves its own key order. All names are unique within
/// a map and no longer than 128 UTF-8 bytes. The list of body parts
/// scheduled for stiffness is empty in both supported shapes.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitness {
    /// Three stiffness increments by body region.
    pub increase: Vec<(String, f32)>,
    /// Three stiffness timers by body region.
    pub timers: Vec<(String, i32)>,
    /// Regularity values for one or two exercises.
    pub regularity: Vec<(String, f32)>,
    /// Exercise timers in game units, one per regularity entry.
    pub exercises: Vec<(String, i64)>,
}

/// Bounds the two observed exercise histories.
impl Fitness {
    /// Checks the four map sizes before transmission or use.
    ///
    /// # Errors
    ///
    /// Rejects missing or extra entries and mismatched exercise counts.
    pub(super) fn validate(&self) -> Result<(), Error> {
        if self.increase.len() != 3
            || self.timers.len() != 3
            || !(1..=2).contains(&self.regularity.len())
            || self.exercises.len() != self.regularity.len()
        {
            return Err(Error::Length);
        }
        Ok(())
    }
}

/// Conversions for the three observed one-byte masks.
impl Fields {
    /// Reads the mask and its selected values from `r`.
    ///
    /// # Errors
    ///
    /// Rejects unsupported masks, nonempty lists, invalid maps and incomplete fields.
    pub(super) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        match r.take()? {
            [7] if r.take()? == [0; 12] => Ok(Self::EmptyLists),
            [8] => Ok(Self::Main(MainFields::read(r)?)),
            [32] => {
                let increase = r.entries(Reader::float)?;
                let timers = r.entries(Reader::int)?;
                let regularity = r.entries(Reader::float)?;
                if r.int()? != 0 {
                    return Err(Error::Unsupported);
                }
                let exercises = r.entries(|r| Ok(i64::from_be_bytes(r.take()?)))?;
                Ok(Self::Fitness(Fitness {
                    increase,
                    timers,
                    regularity,
                    exercises,
                }))
            }
            _ => Err(Error::Unsupported),
        }
    }

    /// Appends the mask and its corresponding fields to `w`.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite readings, invalid keys and repeated map entries.
    pub(super) fn write(&self, w: &mut Writer) -> Result<(), Error> {
        match self {
            Self::EmptyLists => {
                w.0.push(7);
                w.0.extend([0; 12]);
            }
            Self::Main(main) => {
                w.0.push(8);
                main.write(w)?;
            }
            Self::Fitness(f) => {
                w.0.push(32);
                w.entries(&f.increase, |w, v| w.float(*v))?;
                w.entries(&f.timers, |w, v| {
                    w.int(*v);
                    Ok(())
                })?;
                w.entries(&f.regularity, |w, v| w.float(*v))?;
                w.int(0);
                w.entries(&f.exercises, |w, v| {
                    w.0.extend(v.to_be_bytes());
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}
