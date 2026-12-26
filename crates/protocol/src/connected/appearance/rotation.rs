//! Version-253 world rotation fields for plain, nonwearable supplies.

use super::{Clothing, Definitions, Error, HOUSEHOLD_FIELDS, Reader};

/// Initialized nonwearable item with zero wet cooldown and secondary bit 30.
const ROTATED: [u8; 9] = [0x40, 0x42, 0, 0x20, 0, 0, 0, 0, 0];

/// Reads the exact three-angle `fields` variant, returning absence for any other form.
fn read(fields: &[u8]) -> Option<[f32; 3]> {
    let mut r = Reader(fields.strip_prefix(&ROTATED)?);
    let mut angles = [0.0; 3];
    for angle in &mut angles {
        *angle = r.number(0.0, 360.0).ok()?;
    }
    r.0.is_empty().then_some(angles)
}

/// Checks the ordinary supply form and its one supported placement extension.
pub(super) fn supply(fields: &[u8]) -> bool {
    fields == HOUSEHOLD_FIELDS || read(fields).is_some()
}

/// Modifies an existing supply without touching its registry or instance identity.
impl Clothing {
    /// Returns explicit XYZ world rotations in degrees, or absence.
    ///
    /// A newly dropped supply has no saved angles. See [`Self::with_rotation`].
    pub fn rotation(&self) -> Option<[f32; 3]> {
        read(&self.record.fields)
    }

    /// Returns this supply with the requested `angles` in XYZ order in degrees.
    ///
    /// Use the same `definitions` that admitted the instance. Its tile offsets
    /// and drop time are separate fields of the world object.
    ///
    /// # Errors
    ///
    /// Rejects unsupported records, registry changes and non-finite angles
    /// or values outside the inclusive interval from 0 to 360.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, Definitions}, equipment::ItemId};
    /// let mut defs = Definitions::default();
    /// defs.register_plain("Paperclip", 3407, 10)?;
    /// let item = Clothing::loot(ItemId(315), "Paperclip", &defs)?;
    /// let turned = item.with_rotation([0.0, 90.0, 45.0], &defs)?;
    /// assert_eq!(turned.rotation(), Some([0.0, 90.0, 45.0]));
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn with_rotation(
        &self,
        angles: [f32; 3],
        definitions: &Definitions,
    ) -> Result<Self, Error> {
        if !supply(&self.record.fields) || self.flashlight().is_some() {
            return Err(Error::Field);
        }
        let mut fields = ROTATED.to_vec();
        for angle in angles {
            fields.extend(angle.to_be_bytes());
        }
        let next = Self::plain(self.id(), self.record.registry, &fields, definitions)?;
        if next.record.kind != self.record.kind || next.record.weight != self.record.weight {
            return Err(Error::Field);
        }
        Ok(next)
    }
}
