//! Strict version-253 nonwearable alarm records, independent of worn watch layers.

use super::{Clothing, Definitions, Error, HOUSEHOLD_FIELDS, Inventory, ItemId, Reader, take};

/// Unique short script key for the reviewed nonwearable alarm.
pub(super) const KEY: &str = "AlarmClock2";

/// An idle clock's multiplayer schedule. See [`Clothing::alarm_clock`].
///
/// The suppression bucket follows the ring start field in a save and
/// precedes the enabled flag in IDs 140 and 141.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alarm {
    /// Local game hour, 0 through 23.
    pub hour: i32,
    /// Minute within the hour in multiples of ten.
    pub minute: i32,
    /// Whether the alarm is armed.
    pub enabled: bool,
    /// Minute bucket suppressed by a stop, or −1 for none.
    pub suppressed: i32,
}

/// Validates the closed set of multiplayer clock values.
impl Alarm {
    /// Returns whether the schedule fits a nonwearable clock's save.
    fn valid(self) -> bool {
        (0..24).contains(&self.hour)
            && (0..60).contains(&self.minute)
            && self.minute % 10 == 0
            && (self.suppressed == -1
                || ((0..60).contains(&self.suppressed) && self.suppressed % 10 == 0))
    }
}

/// Reads an idle alarm from `fields`, returning absence for any unsupported state.
pub(super) fn read(fields: &[u8]) -> Option<Alarm> {
    let mut r = Reader(fields.strip_prefix(&HOUSEHOLD_FIELDS)?);
    let hour = r.int().ok()?;
    let minute = r.int().ok()?;
    let enabled = match r.bytes(1).ok()? {
        [0] => false,
        [1] => true,
        _ => return None,
    };
    if take::<4>(&mut r.0).ok()? != (-1_f32).to_be_bytes() {
        return None;
    }
    let clock = Alarm {
        hour,
        minute,
        enabled,
        suppressed: r.int().ok()?,
    };
    (r.0.is_empty() && clock.valid()).then_some(clock)
}

/// Builds and reads the dedicated clock save variant.
impl Clothing {
    /// Creates a nonwearable clock for an allocated `id` and trusted `definitions`.
    ///
    /// The caller verifies custody before replacing the `alarm` schedule.
    ///
    /// # Errors
    ///
    /// Rejects invalid times, unknown or ambiguous entries, clothing metadata
    /// and nonpositive identities.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Alarm, Clothing, Definitions}, equipment::ItemId};
    /// let mut defs = Definitions::default();
    /// defs.clothing.insert("AlarmClock2".into(), (77, String::new(), String::new()));
    /// let alarm = Alarm { hour: 8, minute: 30, enabled: true, suppressed: -1 };
    /// let clock = Clothing::alarm_clock(ItemId(315), alarm, &defs)?;
    /// assert_eq!(clock.alarm(), Some(alarm));
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn alarm_clock(id: ItemId, alarm: Alarm, definitions: &Definitions) -> Result<Self, Error> {
        let (registry, _, _) = definitions.clothing.get(KEY).ok_or(Error::Field)?;
        let mut fields = HOUSEHOLD_FIELDS.to_vec();
        fields.extend(alarm.hour.to_be_bytes());
        fields.extend(alarm.minute.to_be_bytes());
        fields.push(u8::from(alarm.enabled));
        fields.extend((-1_f32).to_be_bytes());
        fields.extend(alarm.suppressed.to_be_bytes());
        Self::plain(id, *registry, &fields, definitions)
    }

    /// Returns a saved nonwearable schedule or absence. See [`Self::alarm_clock`].
    pub fn alarm(&self) -> Option<Alarm> {
        if self.record.kind.strip_prefix("Base.") != Some(KEY) {
            return None;
        }
        read(&self.record.fields)
    }
}

/// Changes only an existing root clock while preserving hand and inventory indices.
impl Inventory {
    /// Replaces the schedule of `id` using the same `definitions` that restored it.
    ///
    /// See [`Clothing::alarm_clock`] for an example of a valid `alarm`.
    ///
    /// # Errors
    ///
    /// Leaves this inventory unchanged on an unknown item, invalid schedule,
    /// unsupported record, nested item or changed registry identity.
    pub fn set_alarm(
        &mut self,
        id: ItemId,
        alarm: Alarm,
        definitions: &Definitions,
    ) -> Result<(), Error> {
        let old = self
            .items
            .iter_mut()
            .find(|it| it.id() == id)
            .ok_or(Error::Index)?;
        let next = Clothing::alarm_clock(id, alarm, definitions)?;
        if old.alarm().is_none() || old.record.registry != next.record.registry {
            return Err(Error::Field);
        }
        *old = next;
        Ok(())
    }
}
