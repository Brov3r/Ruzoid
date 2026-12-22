//! Inventory ownership and projection of version-253 saves for remote viewers.

use super::{Appearance, OnlineId};
use crate::{
    character::{Body, Definitions, MAX_SAVE, verified_xp},
    create::{Descriptor, Reader},
    equipment::{Actor, Garment, Item, ItemId, Packet},
    login::{Error, take},
    world::Writer,
};
use std::sync::Arc;

/// One immutable, verified starter item shared by saved and staged views.
struct Record {
    /// Registry index in this world's dictionary.
    registry: i16,
    /// Unique instance reference within the inventory.
    id: ItemId,
    /// Complete item record including the seven-byte identity.
    bytes: Vec<u8>,
    /// Item-specific suffix borrowed by the equipment codec.
    fields: Vec<u8>,
    /// Count of visual bytes after the single-byte item flags.
    visual_len: usize,
    /// Base-qualified definition name.
    kind: String,
    /// Canonical location from the server definition.
    location: String,
    /// Base and alternate texture indices in save order.
    textures: [i32; 2],
    /// Quantized RGB channels.
    rgb: [u8; 3],
}

/// One verified clothing instance. See [`Inventory`].
///
/// Cloning shares immutable data for staging changes. Only the server
/// may authorize transfer of an item between inventories.
#[derive(Clone)]
pub struct Clothing {
    /// Content shared across staged inventory updates.
    record: Arc<Record>,
    /// Current index participates in the saved equipment table.
    equipped: bool,
}

/// Access to trusted starter records and their public wire projections.
impl Clothing {
    /// Parses one unframed item `record` using this world's `definitions`. See [`Inventory`].
    ///
    /// Call only for server-owned data. Parsing never grants ownership.
    ///
    /// # Errors
    ///
    /// Rejects records over 4096 bytes, invalid identities, mismatched dictionary
    /// entries, unsupported condition or textures and incomplete or trailing fields.
    pub fn from_record(record: &[u8], definitions: &Definitions) -> Result<Self, Error> {
        if record.len() > 4096 {
            return Err(Error::Length);
        }
        let mut item = Reader(record);
        let registry = i16::from_be_bytes(take(&mut item.0)?);
        if registry < 0 || item.bytes(1)? != [0xff] {
            return Err(Error::Field);
        }
        let id = ItemId(item.int()?);
        let fields = item.0;
        if id.0 <= 0 || item.bytes(1)? != [0x48] {
            return Err(Error::Field);
        }
        let start = item.0;
        let [flags] = take(&mut item.0)?;
        let kind = item.text()?;
        let key = kind.strip_prefix("Base.").ok_or(Error::Field)?;
        let (expected, asset, location) = definitions.clothing.get(key).ok_or(Error::Field)?;
        if flags & !6 != 9
            || registry != *expected
            || !item.text()?.is_empty()
            || asset.is_empty()
            || item.text()? != asset
            || location.trim().is_empty()
            || location.len() > 256
            || location.chars().any(char::is_control)
        {
            return Err(Error::Field);
        }
        let rgb = take(&mut item.0)?;
        let mut textures = [-1; 2];
        for (index, bit) in textures.iter_mut().zip([2, 4]) {
            if flags & bit != 0 {
                let [value] = take(&mut item.0)?;
                if value > 127 {
                    return Err(Error::Field);
                }
                *index = i32::from(value);
            }
        }
        // Zero hue and six empty body-part arrays in pristine starter clothing.
        if item.bytes(10)? != [0; 10] {
            return Err(Error::Field);
        }
        let visual_len = item.consumed(start)?.len();
        if item.int()? != 0x02002000
            || item.int()? != 0
            || item.bytes(1)? != [0x10]
            || item.0 != 2.0_f32.to_be_bytes()
        {
            return Err(Error::Field);
        }
        Ok(Self {
            record: Arc::new(Record {
                registry,
                id,
                fields: fields.to_vec(),
                bytes: record.to_vec(),
                visual_len,
                kind: kind.to_owned(),
                location: location.clone(),
                textures,
                rgb,
            }),
            equipped: false,
        })
    }

    /// Returns this item's positive inventory identity. See [`Inventory`].
    pub fn id(&self) -> ItemId {
        self.record.id
    }

    /// Borrows the item bytes without a size or group prefix. See [`Inventory`].
    pub fn record(&self) -> &[u8] {
        &self.record.bytes
    }

    /// Borrows the version-253 payload for an authorized transfer. See [`Inventory`].
    pub fn item(&self) -> Item<'_> {
        Item {
            registry: self.record.registry,
            id: self.id(),
            fields: &self.record.fields,
        }
    }

    /// Borrows the item fields sent in a clothing update. See [`Inventory`].
    pub fn garment(&self) -> Garment<'_> {
        let [base, texture] = self.record.textures;
        let [r, g, b] = self.record.rgb.map(|n| f32::from(n) / 255.0);
        Garment {
            id: self.id(),
            kind: &self.record.kind,
            location: &self.record.location,
            texture,
            base,
            tint: [r, g, b, 1.0],
        }
    }

    /// Returns the number of bytes occupied by the location and inventory index.
    fn worn_size(&self) -> usize {
        self.record.location.len() + 4
    }
}

/// Immutable save sections retained across wear changes.
struct Original {
    /// Character prefix up to the inventory group count.
    prefix: Vec<u8>,
    /// Descriptor and human visual without private player fields.
    visuals: Vec<u8>,
    /// Verified health, XP and post-equipment player settings.
    body: Body,
}

/// A server-owned saved inventory and its independently indexed worn items.
///
/// Cloning stages a bounded list of item handles while sharing the validated
/// save sections. Serialize changes before committing the new state.
/// The caller handles persistence and authorization.
///
/// # Examples
///
/// ```
/// use protocol::{character::{Definitions, Inventory}, connected::OnlineId,
///     equipment::ItemId, login::Error};
/// fn remove_layer(save: &[u8], definitions: &Definitions, id: ItemId, owner: OnlineId)
///     -> Result<(Vec<u8>, Vec<u8>), Error> {
///     let mut inventory = Inventory::from_character(save, definitions)?;
///     inventory.set_worn(id, false)?;
///     assert!(inventory.get(id).is_some());
///     assert!(!inventory.worn(id));
///     Ok((inventory.to_character()?, inventory.sync(owner)?))
/// }
/// ```
#[derive(Clone)]
pub struct Inventory {
    /// Unchanged player sections shared by prospective mutations.
    original: Arc<Original>,
    /// Ordered groups, each owning exactly one garment.
    items: Vec<Clothing>,
}

/// Server-side ownership checks and persistent wear changes.
impl Inventory {
    /// Loads an owned inventory from a Ruzoid `character` and trusted `definitions`.
    ///
    /// Accepts the output of [`crate::character::initial`] and subsequent
    /// position and clothing updates. See [`Inventory`].
    ///
    /// # Errors
    ///
    /// Rejects saves over 32 KiB, unsupported player data, duplicate identities,
    /// invalid dictionary or equipment references, malformed fields and trailing data.
    pub fn from_character(character: &[u8], definitions: &Definitions) -> Result<Self, Error> {
        if character.len() > MAX_SAVE {
            return Err(Error::Length);
        }
        let mut reader = Reader(character);
        if reader.bytes(10)? != [1, 1, 0, 0, 0, 0, 0, 0, 0, 0] {
            return Err(Error::Field);
        }
        for _ in 0..2 {
            if reader.number(0.0, 65536.0)? >= 65536.0 {
                return Err(Error::Field);
            }
        }
        reader.number(-32.0, 31.0)?;
        if reader.int()? != 5 || reader.bytes(2)? != [0, 1] {
            return Err(Error::Field);
        }
        let start = reader.0;
        let descriptor = Descriptor::read(&mut reader)?;
        reader.appearance()?;
        let visuals = reader.consumed(start)?.to_vec();
        if reader.text()? != "none" || reader.bytes(1)? != [1] {
            return Err(Error::Field);
        }
        let prefix = reader.consumed(character)?.to_vec();
        let count = reader.count(32)?;
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            if reader.int()? != 1 {
                return Err(Error::Field);
            }
            let size = usize::try_from(reader.int()?).map_err(|_| Error::Length)?;
            let item = Clothing::from_record(reader.bytes(size)?, definitions)?;
            if items.iter().any(|other: &Clothing| other.id() == item.id()) {
                return Err(Error::Field);
            }
            items.push(item);
        }
        if reader.bytes(1)? != [0] || reader.int()? != 50 {
            return Err(Error::Field);
        }
        let locations: Vec<_> = items
            .iter()
            .map(|item| item.record.location.as_str())
            .collect();
        let mut body = verified_xp(reader.0, &descriptor, &locations, definitions)?;
        for index in body.worn.drain(..) {
            items.get_mut(index).ok_or(Error::Index)?.equipped = true;
        }
        Ok(Self {
            original: Arc::new(Original {
                prefix,
                visuals,
                body,
            }),
            items,
        })
    }

    /// Borrows every owned garment in inventory order. See [`Inventory`].
    pub fn items(&self) -> &[Clothing] {
        &self.items
    }

    /// Iterates over worn items in equipment table order. See [`Inventory`].
    pub fn worn_items(&self) -> impl Iterator<Item = &Clothing> {
        self.items.iter().filter(|item| item.equipped)
    }

    /// Returns the owned item with `id`, or `None` if absent. See [`Inventory`].
    pub fn get(&self, id: ItemId) -> Option<&Clothing> {
        self.items.iter().find(|item| item.id() == id)
    }

    /// Returns whether `id` is both owned and worn. See [`Inventory`].
    pub fn worn(&self, id: ItemId) -> bool {
        self.get(id).is_some_and(|item| item.equipped)
    }

    /// Computes the complete save length, including group, container and count fields.
    fn size(&self) -> usize {
        let body = &self.original.body;
        // Two-byte group count, five-byte container trailer and one-byte wear count.
        self.original.prefix.len()
            + 8
            + body.before.len()
            + body.after.len()
            + self
                .items
                .iter()
                .map(|item| item.record().len() + 8)
                .sum::<usize>()
            + self.worn_items().map(Clothing::worn_size).sum::<usize>()
    }

    /// Sets the worn state of `id` to `worn` and reports whether it changed.
    ///
    /// Removing a layer leaves its inventory identity intact. See [`Inventory`].
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged on an unknown item, an occupied location
    /// or an oversized resulting save.
    pub fn set_worn(&mut self, id: ItemId, worn: bool) -> Result<bool, Error> {
        let item = self.get(id).ok_or(Error::Index)?;
        if item.equipped == worn {
            return Ok(false);
        }
        if worn {
            if self
                .worn_items()
                .any(|other| other.record.location == item.record.location)
            {
                return Err(Error::Field);
            }
            if self.size() + item.worn_size() > MAX_SAVE {
                return Err(Error::Length);
            }
        }
        self.items
            .iter_mut()
            .find(|item| item.id() == id)
            .ok_or(Error::Index)?
            .equipped = worn;
        Ok(true)
    }

    /// Removes and unequips `id`, returning its complete transfer record. See [`Inventory`].
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged if the instance is absent.
    pub fn take(&mut self, id: ItemId) -> Result<Clothing, Error> {
        let index = self
            .items
            .iter()
            .position(|item| item.id() == id)
            .ok_or(Error::Index)?;
        let mut item = self.items.remove(index);
        item.equipped = false;
        Ok(item)
    }

    /// Adds `item` unequipped after the caller authorizes a transfer in the same world.
    ///
    /// Stage the change on a clone until storage succeeds. See [`Inventory`].
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged on a duplicate ID, more than 32 items
    /// or a resulting save above 32 KiB.
    pub fn insert(&mut self, mut item: Clothing) -> Result<(), Error> {
        if self.get(item.id()).is_some() {
            return Err(Error::Field);
        }
        if self.items.len() >= 32 || self.size() + 8 + item.record().len() > MAX_SAVE {
            return Err(Error::Length);
        }
        item.equipped = false;
        self.items.push(item);
        Ok(())
    }

    /// Rebuilds the version-253 save with current inventory indices. See [`Inventory`].
    ///
    /// The position belongs to the loaded snapshot. The database worker must
    /// merge its latest coordinate checkpoint before storing the replacement.
    ///
    /// # Errors
    ///
    /// Rejects an unrepresentable count, index, location or save length.
    pub fn to_character(&self) -> Result<Vec<u8>, Error> {
        let mut out = Writer(Vec::with_capacity(self.size()));
        out.0.extend_from_slice(&self.original.prefix);
        out.0.extend(
            i16::try_from(self.items.len())
                .map_err(|_| Error::Length)?
                .to_be_bytes(),
        );
        for item in &self.items {
            out.int(1);
            out.int(i32::try_from(item.record().len()).map_err(|_| Error::Length)?);
            out.0.extend_from_slice(item.record());
        }
        out.0.push(0);
        out.int(50);
        out.0.extend_from_slice(&self.original.body.before);
        out.0
            .push(u8::try_from(self.worn_items().count()).map_err(|_| Error::Length)?);
        for (index, item) in self.items.iter().enumerate() {
            if item.equipped {
                out.utf(&item.record.location)?;
                out.0.extend(
                    i16::try_from(index)
                        .map_err(|_| Error::Length)?
                        .to_be_bytes(),
                );
            }
        }
        out.0.extend_from_slice(&self.original.body.after);
        if out.0.len() > MAX_SAVE {
            return Err(Error::Length);
        }
        Ok(out.0)
    }

    /// Builds public fields for future observer introductions. See [`Inventory`].
    ///
    /// # Errors
    ///
    /// Rejects an unrepresentable count or inconsistent item visual length.
    pub fn appearance(&self) -> Result<Appearance, Error> {
        let mut visuals = self.original.visuals.clone();
        let count = i16::try_from(self.worn_items().count()).map_err(|_| Error::Length)?;
        visuals.extend(count.to_be_bytes());
        for item in self.worn_items() {
            let record = &item.record;
            visuals.extend_from_slice(
                record
                    .fields
                    .get(1..=record.visual_len)
                    .ok_or(Error::Length)?,
            );
        }
        Ok(Appearance {
            visuals,
            experience: self.original.body.experience.clone(),
        })
    }

    /// Builds server ID 17 for `actor` using only owned worn layers. See [`Inventory`].
    ///
    /// Use the same envelope for the local owner and authorized observers.
    ///
    /// # Errors
    ///
    /// Rejects the unobserved empty update, an invalid online ID or unencodable equipment.
    pub fn sync(&self, actor: OnlineId) -> Result<Vec<u8>, Error> {
        if self.worn_items().next().is_none() {
            return Err(Error::Length);
        }
        Packet::Clothing {
            actor: Actor::Online(actor),
            items: self.worn_items().map(Clothing::garment).collect(),
        }
        .encode()
        .map_err(|_| Error::Field)
    }
}

/// Constructs observer data once per character load.
impl Appearance {
    /// Validates a server-generated `character` against the current world's `definitions`.
    ///
    /// Returns public appearance and XP fields for worn layers only.
    /// No inventory IDs, health data or player settings are retained.
    /// See [`crate::connected::RemotePlayer`].
    ///
    /// # Errors
    ///
    /// Propagates [`Inventory::from_character`] and [`Inventory::appearance`] errors.
    pub fn from_character(character: &[u8], definitions: &Definitions) -> Result<Self, Error> {
        Inventory::from_character(character, definitions)?.appearance()
    }
}
