//! Controlled drainable saves for two battery-powered lights.

use super::{Clothing, Definitions, Error, HOUSEHOLD_FIELDS, Inventory, ItemId, MAX_SAVE};
use crate::reference::{
    self, Direction,
    Value::{Bool, F32, I16, I32, U8},
};

/// Short keys of the reviewed drainable scripts.
pub(super) const KEYS: [&str; 2] = ["HandTorch", "Torch"];

/// Returns the maximum integer uses and weight in thousandths for `kind`.
pub(super) fn limits(kind: &str) -> Option<(i32, u16)> {
    match kind {
        "HandTorch" => Some((166, 500)),
        "Torch" => Some((142, 1000)),
        _ => None,
    }
}

/// Reads the canonical power flag and charge for `kind` from `fields`.
///
/// The default count of one must be omitted. Empty lights can only be off.
pub(super) fn read(kind: &str, fields: &[u8]) -> Option<(bool, i32)> {
    let (max, _) = limits(kind)?;
    let (uses, tail) = match fields {
        [0x40, tail @ ..] => (1, tail),
        [0x41, a, b, c, d, tail @ ..] => {
            let count = i32::from_be_bytes([*a, *b, *c, *d]);
            if count == 1 || !(0..=max).contains(&count) {
                return None;
            }
            (count, tail)
        }
        _ => return None,
    };
    match tail {
        [2, 0, 32, 0, 0, 0, 0, 0] => Some((false, uses)),
        [2, 0, 32, 2, 0, 0, 0, 0] if uses > 0 => Some((true, uses)),
        _ => None,
    }
}

/// Builds the initialized item suffix for the validated `active` flag and `uses`.
pub(super) fn fields(active: bool, uses: i32) -> Vec<u8> {
    let mut base = HOUSEHOLD_FIELDS;
    if active {
        base[4] |= 2;
    }
    if uses == 1 {
        return base.to_vec();
    }
    let mut out = vec![0x41];
    out.extend(uses.to_be_bytes());
    out.extend_from_slice(&base[1..]);
    out
}

/// Accesses power only on the two supported battery-powered item types.
impl Clothing {
    /// Returns the power flag and integer uses, or absence for any other item.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, Definitions}, equipment::ItemId};
    /// let mut defs = Definitions::default();
    /// defs.clothing.insert("HandTorch".into(), (1927, String::new(), String::new()));
    /// let light = Clothing::loot(ItemId(315), "HandTorch", &defs)?;
    /// assert_eq!(light.flashlight(), Some((false, 166)));
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn flashlight(&self) -> Option<(bool, i32)> {
        read(self.record.kind.strip_prefix("Base.")?, &self.record.fields)
    }

    /// Returns whether a held light must be switched off before release.
    pub(super) fn lit(&self) -> bool {
        matches!(self.flashlight(), Some((true, _)))
    }
}

/// Applies a single validated power transition to a held root instance.
impl Inventory {
    /// Compares the primary player's ID 136 `body` against a held root light.
    ///
    /// A valid discrepancy returns the instance, saved activation and exact
    /// integer charge for a private ID 143 correction. A match returns absence.
    /// The caller checks the session and excludes pending changes. No reported
    /// field modifies the inventory. See [Inventory] for loading an owner.
    ///
    /// # Errors
    ///
    /// Rejects other containers, unsupported fields, unknown or unheld lights,
    /// impossible use counts and fractions inconsistent with the item script.
    pub fn reconcile_light_stats(&self, body: &[u8]) -> Result<Option<(ItemId, bool, i32)>, Error> {
        if body.len() != 29 || !body.starts_with(&[0x86, 0, 136]) {
            return Err(Error::Message);
        }
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let [
            U8(7),
            I16(0),
            I32(instance),
            I32(10),
            I32(uses),
            F32(fraction),
            Bool(false),
            F32(1.0),
            Bool(false),
            Bool(false),
        ] = fields.as_slice()
        else {
            return Err(Error::Field);
        };
        let id = ItemId(*instance);
        if id.0 <= 0 || !self.held(id) {
            return Err(Error::Index);
        }
        let light = self.get(id).ok_or(Error::Index)?;
        let (active, saved) = light.flashlight().ok_or(Error::Field)?;
        let kind = light
            .record
            .kind
            .strip_prefix("Base.")
            .ok_or(Error::Field)?;
        let (max, _) = limits(kind).ok_or(Error::Field)?;
        let step = match kind {
            "HandTorch" => 0.006_f32,
            "Torch" => 0.007_f32,
            _ => return Err(Error::Field),
        };
        // The client sends uses * UseDelta, not uses / getMaxUses().
        let count = u16::try_from(*uses).map_err(|_| Error::Field)?;
        if *uses > max || fraction.to_bits() != (f32::from(count) * step).to_bits() {
            return Err(Error::Field);
        }
        Ok((*uses != saved).then_some((id, active, saved)))
    }

    /// Changes the held light `id` using the same `definitions` as admission.
    ///
    /// A supplied `switch` requests that power state without changing the
    /// charge. Absence consumes one server-authorized interval of battery
    /// life. Returns the new state and count. See [`Clothing::flashlight`].
    ///
    /// # Errors
    ///
    /// Rejects unheld or unsupported items, empty batteries, unchanged
    /// switches, draining an inactive light and oversized character saves.
    /// A failure leaves the inventory untouched.
    pub fn update_light(
        &mut self,
        id: ItemId,
        switch: Option<bool>,
        definitions: &Definitions,
    ) -> Result<(bool, i32), Error> {
        if !self.held(id) {
            return Err(Error::Field);
        }
        let current = self.get(id).ok_or(Error::Index)?;
        let (active, count) = current.flashlight().ok_or(Error::Field)?;
        let (on, uses) = match switch {
            Some(on) if on != active && count > 0 => (on, count),
            None if active && count > 0 => (count > 1, count - 1),
            _ => return Err(Error::Field),
        };
        let next = Clothing::plain(id, current.record.registry, &fields(on, uses), definitions)?;
        if next.record.kind != current.record.kind
            || self.size() + next.record().len() > MAX_SAVE + current.record().len()
        {
            return Err(Error::Field);
        }
        *self
            .items
            .iter_mut()
            .find(|it| it.id() == id)
            .ok_or(Error::Index)? = next;
        Ok((on, uses))
    }
}
