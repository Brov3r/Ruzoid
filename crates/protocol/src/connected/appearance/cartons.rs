//! Source-derived, pristine single-tile boxes, crates and small chests in version-253 inventories.

use super::{Clothing, Definitions, Error, ItemId, Reader, Writer};
use crate::objects::{
    SpriteId,
    furniture::{BOXES, box_key},
};

/// Short dictionary name shared by every supported sprite.
pub(super) const KEY: &str = "Moveable";

/// Common extension flags for a custom name, pickup weight and wet cooldown.
const PREFIX: &[u8] = b"\x40\x02\x00\x20\x88";

/// Returns the exact name and weight for a supported `sprite`, otherwise none.
fn properties(sprite: i32) -> Option<(&'static str, f32)> {
    match sprite {
        95248..=95251 => Some(("Cartbox", 2.0)),
        95260..=95263 => Some(("Small Chest", 3.0)),
        54307 => Some(("Small Crate", 2.0)),
        5136 | 5139 => Some(("Crate", 7.5)),
        193536 | 193537 | 193544 | 193545 => Some(("Military Crate", 7.5)),
        _ => None,
    }
}

/// Returns the world sprite for exactly the supported `fields`, or no match.
pub(super) fn sprite(fields: &[u8]) -> Option<i32> {
    let mut r = Reader(fields.strip_prefix(PREFIX)?);
    let name = r.text().ok()?;
    let weight = r.bytes(4).ok()?;
    if r.bytes(4).ok()? != [0; 4] {
        return None;
    }
    let key = r.text().ok()?;
    let &(id, _) = BOXES.iter().find(|(_, sprite)| *sprite == key)?;
    let (expected, mass) = properties(id)?;
    (r.0 == [0] && name == expected && weight == mass.to_be_bytes()).then_some(id)
}

/// Inventory representation of a picked-up box, crate or small chest.
impl Clothing {
    /// Builds a carried box, crate or small chest with positive instance `id` and world `sprite`.
    ///
    /// Resolve `sprite` from an authorized, empty world object before issuing
    /// this item. All [supported sprites](crate::objects::furniture::box_key) share one script in `definitions`.
    /// The package occupies one root inventory slot and has no carried contents.
    ///
    /// # Errors
    ///
    /// Rejects nonpositive IDs, unsupported sprites and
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
        let key = box_key(SpriteId(sprite)).ok_or(Error::Field)?;
        let (name, weight) = properties(sprite).ok_or(Error::Field)?;
        let registry = definitions.clothing.get(KEY).ok_or(Error::Field)?.0;
        let mut fields = Writer(Vec::with_capacity(18 + name.len() + key.len()));
        fields.0.extend(PREFIX);
        fields.utf(name)?;
        fields.0.extend(weight.to_be_bytes());
        fields.0.extend([0; 4]);
        fields.utf(key)?;
        fields.0.push(0);
        Self::plain(id, registry, &fields.0, definitions)
    }

    /// Returns the original sprite of a [carried box, crate or small chest](Self::carton), otherwise none.
    pub fn carton_sprite(&self) -> Option<i32> {
        sprite(&self.record.fields)
    }
}
