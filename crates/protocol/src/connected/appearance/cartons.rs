//! Source-derived, pristine single-tile cartons in version-253 inventories.

use super::{Clothing, Definitions, Error, ItemId};

/// Short dictionary name shared by every supported sprite.
pub(super) const KEY: &str = "Moveable";

/// Common extension flags, name, weight 2.0, wet cooldown 0.0 and sprite prefix.
///
/// The 23-byte sprite name ends in one varying ASCII digit. The remaining
/// byte is the light flag, always zero for these boxes.
const PREFIX: &[u8] = b"\x40\x02\x00\x20\x88\x00\x07Cartbox\x40\x00\x00\x00\x00\x00\x00\x00\x00\x17furniture_storage_02_1";

/// Returns the world sprite for exactly the supported `fields`, or no match.
pub(super) fn sprite(fields: &[u8]) -> Option<i32> {
    let &[digit @ b'6'..=b'9', 0] = fields.strip_prefix(PREFIX)? else {
        return None;
    };
    Some(95248 + i32::from(digit - b'6'))
}

/// Inventory representation of a picked-up cardboard box.
impl Clothing {
    /// Builds a carried carton with positive instance `id` and world `sprite`.
    ///
    /// Resolve `sprite` from an authorized, empty world object before issuing
    /// this item. The four accepted sprites share one script in `definitions`.
    /// The box occupies one root inventory slot and has no carried contents.
    ///
    /// # Errors
    ///
    /// Rejects nonpositive IDs, sprites outside 95248 through 95251 and
    /// missing, ambiguous or incompatible dictionary entries.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, Definitions}, equipment::ItemId};
    /// let mut defs = Definitions::default();
    /// defs.clothing.insert("Moveable".into(), (54, String::new(), String::new()));
    /// let carton = Clothing::carton(ItemId(100), 95248, &defs)?;
    /// assert_eq!(carton.carton_sprite(), Some(95248));
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn carton(id: ItemId, sprite: i32, definitions: &Definitions) -> Result<Self, Error> {
        if !(95248..=95251).contains(&sprite) {
            return Err(Error::Field);
        }
        let registry = definitions.clothing.get(KEY).ok_or(Error::Field)?.0;
        let mut fields = [0; PREFIX.len() + 2];
        fields[..PREFIX.len()].copy_from_slice(PREFIX);
        fields[PREFIX.len()] = b'6' + u8::try_from(sprite - 95248).map_err(|_| Error::Field)?;
        Self::plain(id, registry, &fields, definitions)
    }

    /// Returns the original sprite of a [carried carton](Self::carton), otherwise none.
    pub fn carton_sprite(&self) -> Option<i32> {
        sprite(&self.record.fields)
    }
}
