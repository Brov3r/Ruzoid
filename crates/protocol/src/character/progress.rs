//! Version-253 craft entries and the owner-only mask 64 of SyncPlayerFields.

use super::{Error, Reader};
use crate::{connected::OnlineId, login::take, world::Writer};

/// Short script keys supported by the one-input handcraft rules.
///
/// The complete set fits below the game's twenty-entry retention threshold.
const KEYS: [&str; 7] = [
    "RipClothing",
    "CraftSheetRope",
    "UntieSheetRope",
    "OpenBoxOfFishingHooks",
    "UnpackBoxOfAdhesiveBandages",
    "UnpackTongueDepressors",
    "OpenBoxOfShotgunShells",
];

/// A completed recipe in the original save order.
#[derive(Clone)]
struct Entry {
    /// Short script key, excluding the module and translation.
    key: &'static str,
    /// Completed actions independent of output quantity.
    count: i32,
    /// In-game survival hours at the most recent successful completion.
    last: f64,
}

/// Distinct validated counters in their version-253 save order.
#[derive(Clone)]
pub(crate) struct History(
    /// At most one entry per supported key.
    Vec<Entry>,
);

/// Checks both representations against the same bounded survivor state.
impl History {
    /// Consumes the remainder of `reader` at or before `hours` survived.
    ///
    /// # Errors
    ///
    /// Rejects unknown or duplicate keys, invalid counts or clocks, truncation
    /// and bytes following the last entry.
    pub(super) fn read(mut reader: Reader<'_>, hours: f64) -> Result<Self, Error> {
        let count = usize::try_from(reader.int()?).map_err(|_| Error::Length)?;
        if count > KEYS.len() {
            return Err(Error::Length);
        }
        let mut entries = Vec::<Entry>::with_capacity(count);
        for _ in 0..count {
            let chars = usize::try_from(reader.int()?).map_err(|_| Error::Length)?;
            let raw = reader.bytes(chars.checked_mul(2).ok_or(Error::Length)?)?;
            let key = KEYS
                .into_iter()
                .find(|key| {
                    raw.iter()
                        .copied()
                        .eq(key.encode_utf16().flat_map(u16::to_be_bytes))
                })
                .ok_or(Error::Field)?;
            let count = reader.int()?;
            let last = f64::from_be_bytes(take(&mut reader.0)?);
            if count <= 0
                || !last.is_finite()
                || last.is_sign_negative()
                || last > hours
                || entries.iter().any(|entry| entry.key == key)
            {
                return Err(Error::Field);
            }
            entries.push(Entry { key, count, last });
        }
        if !reader.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(Self(entries))
    }

    /// Returns the save size including the four-byte table count.
    pub(crate) fn size(&self) -> usize {
        4 + self
            .0
            .iter()
            .map(|entry| 16 + 2 * entry.key.len())
            .sum::<usize>()
    }

    /// Returns the extra bytes needed for `name`, or none for an unavailable counter.
    pub(crate) fn growth(&self, name: &str) -> Option<usize> {
        match self.0.iter().find(|entry| entry.key == name) {
            Some(entry) => (entry.count < i32::MAX).then_some(0),
            None => KEYS.contains(&name).then(|| 16 + 2 * name.len()),
        }
    }

    /// Counts one completion of `name` at the validated survival time `hours`.
    ///
    /// # Errors
    ///
    /// Rejects unsupported names and counter exhaustion without modifying the entry.
    pub(crate) fn complete(&mut self, name: &str, hours: f64) -> Result<(), Error> {
        if let Some(entry) = self.0.iter_mut().find(|entry| entry.key == name) {
            entry.count = entry.count.checked_add(1).ok_or(Error::Field)?;
            entry.last = hours;
        } else {
            let key = KEYS
                .into_iter()
                .find(|&key| key == name)
                .ok_or(Error::Field)?;
            self.0.push(Entry {
                key,
                count: 1,
                last: hours,
            });
        }
        Ok(())
    }

    /// Writes a save table to `out` or the reliable ID 28 body for `owner`.
    ///
    /// Save keys count UTF-16 units. The live packet prefixes UTF-8 bytes.
    ///
    /// # Errors
    ///
    /// Rejects empty live reports, unrepresentable counts, names or online identities.
    pub(crate) fn write(&self, out: &mut Writer, owner: Option<OnlineId>) -> Result<(), Error> {
        if let Some(id) = owner {
            if !(0..1024).contains(&id.0) || self.0.is_empty() {
                return Err(Error::Field);
            }
            out.0.extend([0x86, 0, 28]);
            out.0.extend(id.0.to_be_bytes());
            out.0.push(0x40);
        }
        out.int(i32::try_from(self.0.len()).map_err(|_| Error::Length)?);
        for entry in &self.0 {
            if owner.is_some() {
                out.utf(entry.key)?;
            } else {
                out.int(
                    i32::try_from(entry.key.encode_utf16().count()).map_err(|_| Error::Length)?,
                );
                out.0
                    .extend(entry.key.encode_utf16().flat_map(u16::to_be_bytes));
            }
            out.int(entry.count);
            out.0.extend(entry.last.to_be_bytes());
        }
        Ok(())
    }
}
