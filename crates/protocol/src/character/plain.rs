//! Short-key and reverse dictionary lookups for pristine nonwearable supplies.

use super::{Definitions, Error, HashMap, household_weight};

/// Reviewed plain types after the persistent wardrobe and furniture prefix.
///
/// Populate this index once using [`Definitions::register_plain`]. The two
/// directions share one copy of each short key. No wire field supplies weight.
#[derive(Default)]
pub struct PlainItems {
    /// Short keys in strictly increasing byte order for room-specific loot.
    keys: Vec<String>,
    /// Dictionary IDs at the same offsets as `keys`.
    ids: Vec<i16>,
    /// Sparse dictionary ID to key offset, weight in thousandths and full condition.
    records: HashMap<i16, (usize, u16, u16)>,
}

/// Accesses the two immutable dictionary projections.
impl PlainItems {
    /// Borrows registered short keys in byte order. See [`Definitions::register_plain`].
    pub fn keys(&self) -> &[String] {
        &self.keys
    }

    /// Resolves `kind` to an ID, returning none for any unsupported script.
    pub(crate) fn registry(&self, kind: &str) -> Option<i16> {
        let index = self
            .keys
            .binary_search_by(|key| key.as_str().cmp(kind))
            .ok()?;
        self.ids.get(index).copied()
    }

    /// Returns the trusted key, weight and full condition for `registry` when present.
    pub(crate) fn record(&self, registry: i16) -> Option<(&str, u16, u16)> {
        let &(index, weight, condition) = self.records.get(&registry)?;
        Some((self.keys.get(index)?.as_str(), weight, condition))
    }
}

/// Registers catalog entries independently of the character editor.
impl Definitions {
    /// Adds one checked ComboItem `kind` with its wire `registry` index.
    ///
    /// Call in strictly increasing short-key order, after the wardrobe
    /// and furniture definitions. The positive `weight` is measured in
    /// thousandths of an unequipped weight unit. Only the server can decide
    /// whether a script is eligible for the pristine plain-item record.
    /// For scripts overriding the default condition of 10, use
    /// [`Self::register_plain_with_condition`].
    ///
    /// # Errors
    ///
    /// Rejects invalid or repeated keys, duplicate or negative indices,
    /// reserved scripts, unsorted input and zero weight without side effects.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, Definitions}, equipment::ItemId};
    /// let mut definitions = Definitions::default();
    /// definitions.register_plain("Paperclip", 3407, 10)?;
    /// assert_eq!(definitions.plain.keys(), ["Paperclip"]);
    /// let clip = Clothing::loot(ItemId(100), "Paperclip", &definitions)?;
    /// assert_eq!(clip.item().registry, 3407);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn register_plain(&mut self, kind: &str, registry: i16, weight: u16) -> Result<(), Error> {
        self.register_plain_with_condition(kind, registry, weight, 10)
    }

    /// Registers a pristine supply with the script's maximum `condition`.
    ///
    /// See [`Self::register_plain`] for the example and the constraints on
    /// `kind`, `registry` and `weight`. The item save omits full condition.
    ///
    /// # Errors
    ///
    /// Rejects zero condition and all inputs rejected by [`Self::register_plain`].
    pub fn register_plain_with_condition(
        &mut self,
        kind: &str,
        registry: i16,
        weight: u16,
        condition: u16,
    ) -> Result<(), Error> {
        if registry < 0
            || weight == 0
            || condition == 0
            || kind.is_empty()
            || kind.len() > 256 - "Base.".len()
            || !kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || matches!(
                kind,
                "Bag_Schoolbag" | "Moveable" | "AlarmClock2" | "Torch" | "HandTorch"
            )
            || household_weight(kind).is_some()
            || super::ConstructionTool::from_key(kind).is_some()
            || self.clothing.contains_key(kind)
            || self.clothing.values().any(|entry| entry.0 == registry)
            || self.plain.records.contains_key(&registry)
            || self
                .plain
                .keys
                .last()
                .is_some_and(|last| last.as_str() >= kind)
        {
            return Err(Error::Field);
        }
        let index = self.plain.keys.len();
        self.plain.keys.push(kind.to_owned());
        self.plain.ids.push(registry);
        self.plain
            .records
            .insert(registry, (index, weight, condition));
        Ok(())
    }
}
