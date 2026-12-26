//! Monotone survival time and staged owner craft history.

use super::{Arc, Error, Inventory, MAX_SAVE, OnlineId, Writer};

/// Keeps version-253 clocks and ID 28 owner fields consistent.
impl Inventory {
    /// Returns the persisted in-game survival hours. See [Self::record_craft].
    pub fn hours_survived(&self) -> f64 {
        self.original.body.hours
    }

    /// Advances a staged survivor to `hours` of active game time.
    ///
    /// Use the same clock as [Self::record_craft] on departure.
    ///
    /// # Errors
    ///
    /// Rejects negative, nonfinite and decreasing values before mutation.
    pub fn set_hours_survived(&mut self, hours: f64) -> Result<(), Error> {
        if !hours.is_finite() || hours.is_sign_negative() || hours < self.hours_survived() {
            return Err(Error::Field);
        }
        Arc::make_mut(&mut self.original).body.hours = hours;
        Ok(())
    }

    /// Checks if the save can count another completion of the short recipe `name`.
    ///
    /// Call after staging all outputs. See [Self::record_craft].
    pub fn can_record_craft(&self, name: &str) -> bool {
        self.original
            .body
            .crafts
            .growth(name)
            .is_some_and(|extra| self.size() + extra <= MAX_SAVE)
    }

    /// Records one successful action with short recipe `name` at `hours` survived.
    ///
    /// The caller validates the recipe and commits all inventory changes
    /// together before sending the owner any updates.
    ///
    /// # Errors
    ///
    /// Rejects invalid clocks, unsupported names, counter overflow and
    /// profiles exceeding 32 KiB before changing the staged save.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::Inventory, connected::OnlineId, login::Error};
    /// fn finish(staged: &mut Inventory, owner: OnlineId) -> Result<Vec<u8>, Error> {
    ///     let hours = staged.hours_survived() + 0.125;
    ///     staged.record_craft("RipClothing", hours)?;
    ///     staged.sync_crafts(owner)
    /// }
    /// ```
    pub fn record_craft(&mut self, name: &str, hours: f64) -> Result<(), Error> {
        if !self.can_record_craft(name) {
            return Err(Error::Field);
        }
        self.set_hours_survived(hours)?;
        Arc::make_mut(&mut self.original)
            .body
            .crafts
            .complete(name, hours)
    }

    /// Encodes the complete reliable craft update for `owner` after a successful action.
    ///
    /// See [Self::record_craft].
    ///
    /// # Errors
    ///
    /// Rejects an empty history, invalid online identity or unencodable entries.
    pub fn sync_crafts(&self, owner: OnlineId) -> Result<Vec<u8>, Error> {
        let mut writer = Writer::default();
        self.original.body.crafts.write(&mut writer, Some(owner))?;
        Ok(writer.0)
    }
}
