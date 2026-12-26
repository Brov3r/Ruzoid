//! Inventory ownership and projection of version-253 saves for remote viewers.

use super::{Appearance, OnlineId};
use crate::{
    character::{Body, Definitions, MAX_SAVE, exclusive, household_weight, verified_xp},
    create::{Descriptor, Reader},
    equipment::{self, Actor, Garment, Hand, Hands, Item, ItemId, Packet},
    login::{Error, take},
    world::Writer,
};
use std::sync::Arc;

mod alarm;
/// Idle schedule for the nonwearable clock in a version-253 item record.
pub use alarm::Alarm;
mod bags;
mod cartons;
mod effects;
mod fields;
mod lights;
mod progress;
mod rotation;
mod tools;
/// Reviewed nonwearable weapons for construction and demolition.
pub use tools::ConstructionTool;
mod wound;

/// Version-253 ComboItem header, initialization and wet cooldown mask, and f32 zero.
const HOUSEHOLD_FIELDS: [u8; 9] = [0x40, 0x02, 0, 0x20, 0, 0, 0, 0, 0];

/// One immutable item shared by saved and staged views.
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
    /// Full unequipped weight in thousandths, including any bag contents.
    weight: u16,
    /// Canonical location from the server definition, empty for nonwearable items.
    location: String,
    /// Base and alternate texture indices in save order.
    textures: [i32; 2],
    /// Quantized RGB channels.
    rgb: [u8; 3],
    /// Validated contents for a wearable container only.
    bag: Option<Box<bags::Bag>>,
}

/// A validated garment, bag, supply, tool, clock or carried carton. See [`Inventory`].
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

/// Access to trusted item records and their public wire projections.
impl Clothing {
    /// Builds one unequipped loot item of short type `kind` using trusted `definitions`.
    ///
    /// Reserve a positive instance `id` across the world before publishing the
    /// record. A schoolbag starts empty. Other clothing uses a white tint and
    /// leaves texture selection to the client except for the belt's base texture.
    /// [Household items](crate::character::HOUSEHOLD_ITEMS) and
    /// [catalog supplies](Definitions::register_plain) have no visual or slot.
    ///
    /// # Errors
    ///
    /// Rejects a nonpositive ID, malformed or unknown key, incompatible dictionary
    /// entry or an unrepresentable version-253 record. No inventory is changed.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, Definitions}, equipment::ItemId};
    /// let mut definitions = Definitions::default();
    /// definitions.clothing.insert("Belt2".into(), (0, "Belt".into(), "base:belt".into()));
    /// let belt = Clothing::loot(ItemId(100), "Belt2", &definitions)?;
    /// assert_eq!(belt.garment().kind, "Base.Belt2");
    /// assert_eq!(belt.item().id, ItemId(100));
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn loot(id: ItemId, kind: &str, definitions: &Definitions) -> Result<Self, Error> {
        if id.0 <= 0
            || kind == cartons::KEY
            || kind.is_empty()
            || kind.len() > 256 - "Base.".len()
            || !kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Error::Field);
        }
        if kind == bags::KEY {
            return Self::schoolbag(id, definitions);
        }
        if let Some(registry) = definitions.plain.registry(kind) {
            return Self::plain(id, registry, &HOUSEHOLD_FIELDS, definitions);
        }
        let (registry, asset, _) = definitions.clothing.get(kind).ok_or(Error::Field)?;
        if let Some(tool) = ConstructionTool::from_key(kind) {
            return Self::plain(id, *registry, &tool.fields(kind)?, definitions);
        }
        if let Some((uses, _)) = lights::limits(kind) {
            return Self::plain(id, *registry, &lights::fields(false, uses), definitions);
        }
        if household_weight(kind).is_some() {
            return Self::plain(id, *registry, &HOUSEHOLD_FIELDS, definitions);
        }
        let base = if kind == "Belt2" { 0 } else { -1 };
        let record = crate::character::garment(kind, id.0, *registry, asset, [base, -1], [1.0; 4])?;
        Self::from_record(&record, definitions)
    }

    /// Builds a nonwearable `id` with `fields` for one `registry` entry in `definitions`.
    ///
    /// The record carries no type string, so ambiguous indices cannot be resolved.
    ///
    /// # Errors
    ///
    /// Rejects invalid IDs, unknown or ambiguous types, mismatched fields and clothing metadata.
    fn plain(
        id: ItemId,
        registry: i16,
        fields: &[u8],
        definitions: &Definitions,
    ) -> Result<Self, Error> {
        let mut entries = definitions
            .clothing
            .iter()
            .filter(|(_, entry)| entry.0 == registry);
        if id.0 <= 0 || registry < 0 {
            return Err(Error::Field);
        }
        let (kind, weight) = match (definitions.plain.record(registry), entries.next()) {
            (Some((key, weight, _)), None)
                if rotation::supply(fields) && !definitions.clothing.contains_key(key) =>
            {
                (key, weight)
            }
            (None, Some((key, (_, asset, location))))
                if asset.is_empty() && location.is_empty() && entries.next().is_none() =>
            {
                if let Some(tool) = ConstructionTool::from_key(key) {
                    if fields != tool.fields(key)? {
                        return Err(Error::Field);
                    }
                    (key.as_str(), tool.profile().0)
                } else if key == alarm::KEY && alarm::read(fields).is_some() {
                    (key.as_str(), 1000)
                } else if let Some((_, weight)) = lights::limits(key) {
                    lights::read(key, fields).ok_or(Error::Field)?;
                    (key.as_str(), weight)
                } else if key == cartons::KEY && cartons::sprite(fields).is_some() {
                    // Carried cartons never enter a bag.
                    (key.as_str(), 0)
                } else {
                    let weight = household_weight(key)
                        .filter(|_| rotation::supply(fields))
                        .ok_or(Error::Field)?;
                    (key.as_str(), weight * 100)
                }
            }
            _ => return Err(Error::Field),
        };
        let mut bytes = Vec::with_capacity(7 + fields.len());
        bytes.extend(registry.to_be_bytes());
        bytes.push(0xff);
        bytes.extend(id.0.to_be_bytes());
        bytes.extend_from_slice(fields);
        Ok(Self {
            record: Arc::new(Record {
                registry,
                id,
                bytes,
                fields: fields.to_vec(),
                visual_len: 0,
                kind: format!("Base.{kind}"),
                weight,
                location: String::new(),
                textures: [-1; 2],
                rgb: [255; 3],
                bag: None,
            }),
            equipped: false,
        })
    }

    /// Parses one unframed item `record` using this world's `definitions`. See [`Inventory`].
    ///
    /// Call only for server-owned data. Parsing never grants ownership.
    ///
    /// # Errors
    ///
    /// Rejects records over 4096 bytes, invalid identities, mismatched dictionary
    /// entries, unsupported states or textures and incomplete or trailing fields.
    pub fn from_record(record: &[u8], definitions: &Definitions) -> Result<Self, Error> {
        Self::parse(record, definitions, 0)
    }

    /// Reads a canonical `record` at `depth` below the root using trusted `definitions`.
    ///
    /// # Errors
    ///
    /// Rejects invalid garments, mismatched container types and oversized trees.
    fn parse(record: &[u8], definitions: &Definitions, depth: u8) -> Result<Self, Error> {
        if record.len() > bags::MAX_RECORD {
            return Err(Error::Length);
        }
        let mut item = Reader(record);
        let registry = i16::from_be_bytes(take(&mut item.0)?);
        if registry < 0 || item.bytes(1)? != [0xff] {
            return Err(Error::Field);
        }
        let id = ItemId(item.int()?);
        if id.0 <= 0 {
            return Err(Error::Field);
        }
        if rotation::supply(item.0)
            || definitions.plain.record(registry).is_some()
            || [cartons::KEY, alarm::KEY]
                .iter()
                .chain(&lights::KEYS)
                .chain(&tools::KEYS)
                .any(|key| {
                    definitions
                        .clothing
                        .get(*key)
                        .is_some_and(|entry| entry.0 == registry)
                })
        {
            let plain = Self::plain(id, registry, item.0, definitions)?;
            if depth > 0 && plain.lit() {
                return Err(Error::Field);
            }
            return Ok(plain);
        }
        if definitions
            .clothing
            .get(bags::KEY)
            .is_some_and(|entry| entry.0 == registry)
        {
            return bags::decode(record, id, definitions, depth);
        }
        let fields = item.0;
        if item.bytes(1)? != [0x48] {
            return Err(Error::Field);
        }
        let start = item.0;
        let [flags] = take(&mut item.0)?;
        let kind = item.text()?;
        let key = kind.strip_prefix("Base.").ok_or(Error::Field)?;
        let (expected, asset, location) = definitions.clothing.get(key).ok_or(Error::Field)?;
        if matches!(key, bags::KEY | cartons::KEY | alarm::KEY)
            || lights::KEYS.contains(&key)
            || ConstructionTool::from_key(key).is_some()
            || household_weight(key).is_some()
            || definitions.plain.registry(key).is_some()
            || flags & !6 != 9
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
                weight: bags::garment_weight(kind),
                location: location.clone(),
                textures,
                rgb,
                bag: None,
            }),
            equipped: false,
        })
    }

    /// Returns this item's positive inventory identity. See [`Inventory`].
    pub fn id(&self) -> ItemId {
        self.record.id
    }

    /// Returns the full unequipped weight in thousandths, including any bag contents.
    ///
    /// The value comes from the authenticated item definition or the validated
    /// bag record, independent of which hand, slot or container currently owns it.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, Definitions}, equipment::ItemId};
    /// let mut definitions = Definitions::default();
    /// definitions.register_plain("Paperclip", 3407, 10)?;
    /// let item = Clothing::loot(ItemId(1), "Paperclip", &definitions)?;
    /// assert_eq!(item.weight_milli(), 10);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn weight_milli(&self) -> u16 {
        self.record.weight
    }

    /// Returns one member's unequipped weight in thousandths for a matching pair.
    ///
    /// Requires two distinct canonical plain records of the same dictionary type.
    /// Returns absence for unsupported state, bags, clothing, cartons, aliases and
    /// weights outside the reviewed range. The owner still verifies custody.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, Definitions}, equipment::ItemId};
    /// let mut defs = Definitions::default();
    /// defs.register_plain("Paperclip", 3407, 10)?;
    /// let a = Clothing::loot(ItemId(1), "Paperclip", &defs)?;
    /// let b = Clothing::loot(ItemId(2), "Paperclip", &defs)?;
    /// assert_eq!(a.plain_pair_weight_milli(&b), Some(10));
    /// assert_eq!(a.plain_pair_weight_milli(&a), None);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn plain_pair_weight_milli(&self, other: &Self) -> Option<u16> {
        let a = &self.record;
        let b = &other.record;
        (a.id != b.id
            && self.flashlight().is_none()
            && a.registry == b.registry
            && a.kind == b.kind
            && a.weight == b.weight
            && (1..=15_000).contains(&a.weight)
            && [a, b]
                .iter()
                .all(|v| v.fields == HOUSEHOLD_FIELDS && v.location.is_empty() && v.bag.is_none()))
        .then_some(a.weight)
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

    /// Borrows appearance metadata for a clothing update. See [`Inventory`].
    ///
    /// An empty location denotes a nonwearable item. It has no visual and
    /// must never enter a clothing update.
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

    /// Returns the public rendering order of a supported human body location.
    ///
    /// Unknown locations retain their relative order after the stock locations.
    fn layer_order(&self) -> u8 {
        match self.record.location.as_str() {
            "base:belt" => 0,
            "base:underweartop" => 1,
            "base:hat" => 2,
            "base:tanktop" => 3,
            "base:tshirt" => 4,
            "base:shortsleeveshirt" => 5,
            "base:shirt" => 6,
            "base:necklace" => 7,
            "base:socks" => 8,
            "base:shoes" => 9,
            "base:shortsshort" => 10,
            "base:shortpants" => 11,
            "base:pants_skinny" => 12,
            "base:pants" => 13,
            "base:skirt" => 14,
            "base:dress" => 15,
            "base:longskirt" => 16,
            "base:longdress" => 17,
            "base:back" => 18,
            "base:eyes" => 19,
            _ => u8::MAX,
        }
    }

    /// Returns the pristine garment condition or absence for a container layer.
    fn pristine_condition(&self) -> Option<i32> {
        if self.is_bag() {
            return None;
        }
        Some(match self.record.kind.as_str() {
            "Base.Shoes_TrainerTINT" | "Base.Shoes_Strapped" | "Base.Shoes_Random" => 24,
            _ => 10,
        })
    }
}

/// Immutable save sections retained across wear changes.
#[derive(Clone)]
struct Original {
    /// Character prefix up to the inventory group count.
    prefix: Vec<u8>,
    /// Descriptor and human visual in the validated save prefix.
    visuals: std::ops::Range<usize>,
    /// Start of the human visual after the descriptor in the same prefix.
    human_start: usize,
    /// Verified health, XP and post-equipment player settings.
    body: Body,
}

/// A non-owning identity for the immutable survivor data behind [Inventory].
///
/// See [Inventory::vitals_revision]. This token does not retain any inventory
/// items or extend the lifetime of the saved survivor.
pub struct VitalsRevision(
    /// Keeps the identity unique even after the last owner releases the save.
    std::sync::Weak<Original>,
);

/// Allows reuse of owner snapshots across equipment-only changes.
impl VitalsRevision {
    /// Returns whether `inventory` still has the same validated survivor record.
    ///
    /// See [Inventory::vitals_revision] for cache invalidation on a wound.
    pub fn matches(&self, inventory: &Inventory) -> bool {
        std::ptr::eq(self.0.as_ptr(), Arc::as_ptr(&inventory.original))
    }
}

/// A server-owned saved inventory with worn and held item references.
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
///     let _human = inventory.human_visual()?;
///     inventory.set_worn(id, false)?;
///     assert!(inventory.get(id).is_some());
///     assert!(!inventory.worn(id));
///     Ok((inventory.to_character()?, inventory.sync(owner)?))
/// }
/// fn hold(inventory: &mut Inventory, id: ItemId, owner: OnlineId) -> Result<(), Error> {
///     use protocol::equipment::Hand;
///     inventory.equip(id, Hand::Both)?;
///     assert_eq!(inventory.hand_ids(), [Some(id); 2]);
///     assert!(inventory.held(id));
///     let _layers = (inventory.sync_clothing(owner)?, inventory.sync_visuals(owner)?);
///     let local = inventory.sync_visuals(OnlineId(0))?;
///     assert!(inventory.matches_worn_report(&local)?);
///     let _private = inventory.sync_hands(owner)?;
///     let _public = inventory.sync_public_hands(owner)?;
///     inventory.clear_hands(id)?;
///     Ok(())
/// }
/// ```
#[derive(Clone)]
pub struct Inventory {
    /// Unchanged player sections shared by prospective mutations.
    original: Arc<Original>,
    /// Ordered root groups. A container owns its descendants independently.
    items: Vec<Clothing>,
    /// Primary and secondary references into the root inventory, stable across reordering.
    hands: [Option<ItemId>; 2],
}

/// Server-side ownership checks and persistent wear changes.
impl Inventory {
    /// Tracks the current saved health, XP, effects and statistics together.
    ///
    /// A mutation of the shared save detaches it from this revision. A
    /// separately restored character always has a new identity.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::Inventory, login::Error};
    /// fn strike(player: &Inventory) -> Result<(), Error> {
    ///     let version = player.vitals_revision();
    ///     assert!(version.matches(player));
    ///     let injured = player.with_window_wound(2, false, 15.0, 1.8)?;
    ///     assert!(!version.matches(&injured));
    ///     Ok(())
    /// }
    /// ```
    pub fn vitals_revision(&self) -> VitalsRevision {
        VitalsRevision(Arc::downgrade(&self.original))
    }

    /// Returns saved body-part health percentages in anatomy order. See [Inventory].
    ///
    /// The values are finite and bounded to zero through 100 inclusive.
    /// Health is private to the owner unless an inspection is authorized.
    pub fn health(&self) -> [f32; 17] {
        self.body_parts().each_ref().map(|part| part.health)
    }

    /// Borrows the 17 saved body parts in anatomy order. See [Inventory].
    ///
    /// Use only for the owner and inspections with active consent.
    pub fn body_parts(&self) -> &[crate::vitals::Part; 17] {
        &self.original.body.parts
    }

    /// Reads the server-verified XP block for an owner snapshot. See [Inventory].
    ///
    /// # Errors
    ///
    /// Rejects records outside the supported [XP](crate::vitals::Xp) limits.
    pub fn experience(&self) -> Result<crate::vitals::Xp, crate::vitals::Error> {
        crate::vitals::Xp::from_record(&self.original.body.experience)
    }

    /// Loads an owned inventory from a Ruzoid `character` and trusted `definitions`.
    ///
    /// Accepts the output of [`crate::character::initial`] and subsequent
    /// position and clothing updates. See [`Inventory`].
    ///
    /// # Errors
    ///
    /// Rejects saves over 32 KiB, unsupported player data, duplicate identities,
    /// invalid dictionary or equipment references, incompatible layers, malformed
    /// fields and trailing data. Use [Self::restore_character] for older saves.
    pub fn from_character(character: &[u8], definitions: &Definitions) -> Result<Self, Error> {
        Self::from_character_checked(character, definitions, |_, _| true)
    }

    /// Loads a `character` against `definitions` and an additional editor rule.
    ///
    /// The `allows` predicate receives the saved profession and up to 64 distinct
    /// trait names, including automatic grants. It must have no side effects.
    /// The remaining save may still be invalid when the predicate runs.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [Self::from_character] and [Error::Field]
    /// if the editor choices violate the caller's policy.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Definitions, Inventory}, login::Error};
    /// fn load_default(save: &[u8], defs: &Definitions) -> Result<Inventory, Error> {
    ///     Inventory::from_character_checked(save, defs, |job, traits| {
    ///         job == "base:unemployed" && traits.is_empty()
    ///     })
    /// }
    /// ```
    pub fn from_character_checked(
        character: &[u8],
        definitions: &Definitions,
        allows: impl FnOnce(&str, &[&str]) -> bool,
    ) -> Result<Self, Error> {
        let (inventory, displaced) = Self::read_character(character, definitions, allows)?;
        if displaced != 0 {
            return Err(Error::Field);
        }
        Ok(inventory)
    }

    /// Recovers a saved `character` against trusted `definitions` in worn-table order.
    ///
    /// Returns the inventory and the number of conflicting references removed.
    /// Older Ruzoid versions could equip mutually exclusive locations together.
    /// The last conflicting layer wins and all item records remain owned.
    /// Persist the corrected save before allowing conditional inventory writes.
    ///
    /// # Errors
    ///
    /// Rejects the same malformed data as [Self::from_character] except for
    /// conflicting references to distinct, otherwise valid locations.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Definitions, Inventory}, login::Error};
    /// fn repair(save: &[u8], defs: &Definitions) -> Result<Option<Vec<u8>>, Error> {
    ///     let (inventory, count) = Inventory::restore_character(save, defs)?;
    ///     (count != 0).then(|| inventory.to_character()).transpose()
    /// }
    /// ```
    pub fn restore_character(
        character: &[u8],
        definitions: &Definitions,
    ) -> Result<(Self, usize), Error> {
        Self::read_character(character, definitions, |_, _| true)
    }

    /// Reads `character` using `definitions` and checks the design with `allows`.
    ///
    /// Returns an inventory and the number of conflicting layers displaced.
    ///
    /// # Errors
    ///
    /// Propagates [Self::restore_character] errors and rejects disallowed choices.
    fn read_character(
        character: &[u8],
        definitions: &Definitions,
        allows: impl FnOnce(&str, &[&str]) -> bool,
    ) -> Result<(Self, usize), Error> {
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
        let start = reader.consumed(character)?.len();
        let descriptor = Descriptor::read(&mut reader)?;
        let human_start = reader.consumed(character)?.len();
        reader.appearance()?;
        let visuals = start..reader.consumed(character)?.len();
        if reader.text()? != "none" || reader.bytes(1)? != [1] {
            return Err(Error::Field);
        }
        let prefix = reader.consumed(character)?.to_vec();
        let mut items = bags::groups(&mut reader, definitions, 0)?;
        bags::validate(items.iter().flat_map(Clothing::ids))?;
        if reader.bytes(1)? != [0] || reader.int()? != 50 {
            return Err(Error::Field);
        }
        let locations: Vec<_> = items
            .iter()
            .map(|item| item.record.location.as_str())
            .collect();
        let (mut body, indices) =
            verified_xp(reader.0, &descriptor, &locations, definitions, allows)?;
        let mut hands = [None; 2];
        for (hand, index) in hands.iter_mut().zip(indices) {
            if let Some(index) = index {
                let item = items.get(index).ok_or(Error::Index)?;
                if item.carton_sprite().is_some() {
                    return Err(Error::Field);
                }
                *hand = Some(item.id());
            }
        }
        if items.iter().any(|item| {
            let id = Some(item.id());
            let requested = match (hands[0] == id, hands[1] == id) {
                (true, true) => Hand::Both,
                (true, false) => Hand::Primary,
                (false, true) => Hand::Secondary,
                (false, false) => return item.lit(),
            };
            item.construction_tool()
                .is_some_and(|tool| !tool.permits(requested))
        }) {
            return Err(Error::Field);
        }
        let mut displaced = 0;
        for index in body.worn.drain(..) {
            let (earlier, rest) = items.split_at_mut_checked(index).ok_or(Error::Index)?;
            let layer = rest.first_mut().ok_or(Error::Index)?;
            displaced += Self::displace(earlier, &layer.record.location);
            layer.equipped = true;
        }
        Ok((
            Self {
                original: Arc::new(Original {
                    prefix,
                    visuals,
                    human_start,
                    body,
                }),
                items,
                hands,
            },
            displaced,
        ))
    }

    /// Borrows root items in inventory order, excluding bag contents. See [`Inventory`].
    pub fn items(&self) -> &[Clothing] {
        &self.items
    }

    /// Iterates over worn items in equipment table order. See [`Inventory`].
    pub fn worn_items(&self) -> impl Iterator<Item = &Clothing> {
        self.items.iter().filter(|item| item.equipped)
    }

    /// Orders public layers for ID 17, ID 18 and observer introductions.
    ///
    /// The client uses its own body location order to apply condition by
    /// position. Inventory insertion order can diverge after a transfer.
    fn layers(&self) -> impl ExactSizeIterator<Item = &Clothing> {
        let mut layers: Vec<_> = self.worn_items().collect();
        layers.sort_by_key(|layer| layer.layer_order());
        layers.into_iter()
    }

    /// Returns the root item with `id`, or `None` if absent. See [`Inventory`].
    pub fn get(&self, id: ItemId) -> Option<&Clothing> {
        self.items.iter().find(|item| item.id() == id)
    }

    /// Returns whether `id` is both owned and worn. See [`Inventory`].
    pub fn worn(&self, id: ItemId) -> bool {
        self.get(id).is_some_and(|item| item.equipped)
    }

    /// Returns primary and secondary IDs, with absent entries for empty hands.
    ///
    /// A shared item occupies both hands using the same ID. See [Inventory].
    pub fn hand_ids(&self) -> [Option<ItemId>; 2] {
        self.hands
    }

    /// Returns whether either hand references `id`. See [Inventory].
    pub fn held(&self, id: ItemId) -> bool {
        self.hands.contains(&Some(id))
    }

    /// Places the owned item `id` in `hand` and reports whether equipment changed.
    ///
    /// Removes the corresponding worn layer. Moving an item or replacing a
    /// shared item releases both previous references to it. An independent
    /// item in the other hand remains equipped. Displaced items stay in
    /// the root inventory. See [Inventory].
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged if `id` is missing from the root,
    /// identifies a carton, cannot occupy `hand` or would displace a powered light.
    pub fn equip(&mut self, id: ItemId, hand: Hand) -> Result<bool, Error> {
        let [primary, secondary] = self.hands;
        let other = |slot: Option<ItemId>| slot.filter(|&old| old != id && primary != secondary);
        let next = match hand {
            Hand::Primary => [Some(id), other(secondary)],
            Hand::Secondary => [other(primary), Some(id)],
            Hand::Both => [Some(id); 2],
        };
        if self
            .hands
            .iter()
            .flatten()
            .any(|&old| !next.contains(&Some(old)) && self.get(old).is_some_and(Clothing::lit))
        {
            return Err(Error::Field);
        }
        let item = self
            .items
            .iter_mut()
            .find(|item| item.id() == id)
            .ok_or(Error::Index)?;
        if item.carton_sprite().is_some()
            || item
                .construction_tool()
                .is_some_and(|tool| !tool.permits(hand))
        {
            return Err(Error::Field);
        }
        let changed = self.hands != next;
        item.equipped = false;
        self.hands = next;
        Ok(changed)
    }

    /// Clears all hands holding `id`, reporting whether any matched. See [Inventory].
    ///
    /// Other hand items, worn layers and inventory ownership are preserved.
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged if `id` is absent or a powered light.
    pub fn clear_hands(&mut self, id: ItemId) -> Result<bool, Error> {
        if self.get(id).ok_or(Error::Index)?.lit() {
            return Err(Error::Field);
        }
        Ok(self.release(id))
    }

    /// Releases an already resolved item `id` and reports whether either hand changed.
    fn release(&mut self, id: ItemId) -> bool {
        let old = self.hands;
        self.hands = old.map(|slot| slot.filter(|&held| held != id));
        self.hands != old
    }

    /// Computes the complete save length, including group, container and count fields.
    fn size(&self) -> usize {
        let body = &self.original.body;
        // Group count, container trailer, wear count and both pairs of hand indices.
        self.original.prefix.len()
            + 8
            + 12
            + body.before.len()
            + body.history.len()
            + 12
            + body.after.len()
            + body.crafts.size()
            + self
                .items
                .iter()
                .map(|item| item.record().len() + 8)
                .sum::<usize>()
            + self.worn_items().map(Clothing::worn_size).sum::<usize>()
    }

    /// Returns whether `id` can be worn, displacing incompatible locations if needed.
    ///
    /// An absent, nonwearable, held or worn item, an occupied slot or a save that
    /// would exceed the size bound returns false. Use this before policy
    /// dispatch and [`Self::set_worn`] to apply the validated decision.
    /// See [`Inventory`].
    pub fn can_wear(&self, id: ItemId) -> bool {
        self.get(id)
            .is_some_and(|item| !item.equipped && self.check_wear(item).is_ok())
    }

    /// Checks the canonical slot and resulting save size for an unworn `item`.
    ///
    /// # Errors
    ///
    /// Rejects a nonwearable or held item, occupied location or insufficient space.
    fn check_wear(&self, item: &Clothing) -> Result<(), Error> {
        if item.record.location.is_empty()
            || self.held(item.id())
            || self
                .worn_items()
                .any(|other| other.record.location == item.record.location)
        {
            return Err(Error::Field);
        }
        let released = self
            .worn_items()
            .filter(|other| exclusive(&other.record.location, &item.record.location))
            .map(Clothing::worn_size)
            .sum::<usize>();
        if self.size() - released + item.worn_size() > MAX_SAVE {
            return Err(Error::Length);
        }
        Ok(())
    }

    /// Unmarks worn `items` incompatible with `location` and returns their count.
    fn displace(items: &mut [Clothing], location: &str) -> usize {
        let mut count = 0;
        for other in items {
            if other.equipped && exclusive(&other.record.location, location) {
                other.equipped = false;
                count += 1;
            }
        }
        count
    }

    /// Sets the worn state of `id` to `worn` and reports whether it changed.
    ///
    /// Wearing removes incompatible layers in other slots. All affected
    /// garments keep their inventory identities. See [`Inventory`].
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged on an unknown or held item, an occupied location
    /// or an oversized resulting save.
    pub fn set_worn(&mut self, id: ItemId, worn: bool) -> Result<bool, Error> {
        let item = self.get(id).ok_or(Error::Index)?;
        if item.equipped == worn {
            return Ok(false);
        }
        if worn {
            self.check_wear(item)?;
            let record = Arc::clone(&item.record);
            Self::displace(&mut self.items, &record.location);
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
    /// Leaves the inventory unchanged if the instance is absent or a powered light.
    pub fn take(&mut self, id: ItemId) -> Result<Clothing, Error> {
        let index = self
            .items
            .iter()
            .position(|item| item.id() == id)
            .ok_or(Error::Index)?;
        if self.items.get(index).is_some_and(Clothing::lit) {
            return Err(Error::Field);
        }
        self.release(id);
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
    /// Leaves the inventory unchanged on a powered light, a duplicate ID,
    /// more than 32 items or a resulting save above 32 KiB.
    pub fn insert(&mut self, mut item: Clothing) -> Result<(), Error> {
        if item.lit() {
            return Err(Error::Field);
        }
        bags::validate(self.ids().chain(item.ids()))?;
        if self.size() + 8 + item.record().len() > MAX_SAVE {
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
        let mut hands = [-1_i16; 2];
        for (index, slot) in hands.iter_mut().zip(self.hands) {
            if let Some(id) = slot {
                let position = self
                    .items
                    .iter()
                    .position(|item| item.id() == id)
                    .ok_or(Error::Index)?;
                *index = i16::try_from(position).map_err(|_| Error::Length)?;
            }
            out.int(i32::from(*index));
        }
        out.0.extend_from_slice(&self.original.body.history);
        out.0.extend(self.original.body.hours.to_be_bytes());
        out.int(0);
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
        for index in hands {
            out.0.extend(index.to_be_bytes());
        }
        out.0.extend_from_slice(&self.original.body.after);
        self.original.body.crafts.write(&mut out, None)?;
        if out.0.len() > MAX_SAVE {
            return Err(Error::Length);
        }
        Ok(out.0)
    }

    /// Borrows the saved ID 16 visual without the descriptor or clothing. See [`Inventory`].
    ///
    /// # Errors
    ///
    /// Rejects inconsistent visual boundaries in the shared save prefix.
    pub fn human_visual(&self) -> Result<&[u8], Error> {
        self.original
            .prefix
            .get(self.original.human_start..self.original.visuals.end)
            .ok_or(Error::Length)
    }

    /// Builds public fields for future observer introductions. See [`Inventory`].
    ///
    /// # Errors
    ///
    /// Rejects an unrepresentable count or inconsistent item visual length.
    pub fn appearance(&self) -> Result<Appearance, Error> {
        let mut visuals = self
            .original
            .prefix
            .get(self.original.visuals.clone())
            .ok_or(Error::Length)?
            .to_vec();
        let count = i16::try_from(self.worn_items().count()).map_err(|_| Error::Length)?;
        visuals.extend(count.to_be_bytes());
        for item in self.layers() {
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

    /// Resolves `slot` to an owned item or returns absence for an empty hand.
    ///
    /// # Errors
    ///
    /// Rejects a dangling hand reference without changing the inventory.
    fn hand_item(&self, slot: Option<ItemId>) -> Result<Option<&Clothing>, Error> {
        slot.map(|id| self.get(id).ok_or(Error::Index)).transpose()
    }

    /// Builds server ID 19 for the owner `actor` including bag contents. See [Inventory].
    ///
    /// Use [Self::sync_public_hands] for any other connection.
    ///
    /// # Errors
    ///
    /// Rejects an invalid online ID, missing instance or unencodable equipment.
    pub fn sync_hands(&self, actor: OnlineId) -> Result<Vec<u8>, Error> {
        let [primary, secondary] = self.hands;
        Hands::State {
            player: actor,
            primary: self.hand_item(primary)?.map(Clothing::item),
            secondary: self.hand_item(secondary)?.map(Clothing::item),
        }
        .encode()
        .map_err(|_| Error::Field)
    }

    /// Builds observer ID 19 for `actor` with emptied bags. See [Inventory].
    ///
    /// Preserves the held identity, shared slot and visual without changing
    /// the owner's items or disclosing the contents of inventory containers.
    ///
    /// # Errors
    ///
    /// Rejects invalid hand references, unrepresentable public records and
    /// invalid online IDs. No private fallback is returned.
    pub fn sync_public_hands(&self, actor: OnlineId) -> Result<Vec<u8>, Error> {
        let [first, second] = self.hands;
        let primary = self.hand_item(first)?.map(Clothing::emptied).transpose()?;
        let secondary = if first == second {
            primary.clone()
        } else {
            self.hand_item(second)?.map(Clothing::emptied).transpose()?
        };
        Hands::State {
            player: actor,
            primary: primary.as_ref().map(Clothing::item),
            secondary: secondary.as_ref().map(Clothing::item),
        }
        .encode()
        .map_err(|_| Error::Field)
    }

    /// Compares a primary-slot ID 17 or 18 `body` to the current worn layers.
    ///
    /// Returns false for a well-formed difference. No client fields are applied.
    /// See [Inventory] for an example.
    ///
    /// # Errors
    ///
    /// Rejects other actors or IDs, malformed fields, truncation, oversized
    /// lists and unsupported patch records.
    pub fn matches_worn_report(&self, body: &[u8]) -> Result<bool, Error> {
        match body {
            [0x86, 0, 17, 0, 0, 0] => Ok(self.worn_items().next().is_none()),
            [0x86, 0, 17, ..] => {
                let Packet::Clothing { items, .. } =
                    Packet::decode(body, equipment::Source::Client).map_err(|_| Error::Field)?
                else {
                    return Err(Error::Message);
                };
                Ok(self.layers().map(Clothing::garment).eq(items))
            }
            [0x86, 0, 18, ..] => equipment::matches_pristine(
                body,
                self.layers().map(Clothing::pristine_condition),
                self.primary_tool(),
            )
            .map_err(|_| Error::Field),
            _ => Err(Error::Message),
        }
    }

    /// Builds server ID 17 for `actor`, including a zero-count clear. See [Inventory].
    ///
    /// Use the same public layer order with [Self::sync_visuals].
    ///
    /// # Errors
    ///
    /// Rejects an invalid online ID or unencodable equipment.
    pub fn sync_clothing(&self, actor: OnlineId) -> Result<Vec<u8>, Error> {
        if self.worn_items().next().is_none() {
            return equipment::empty_clothing(actor).map_err(|_| Error::Field);
        }
        self.sync(actor)
    }

    /// Builds ID 18 with the pristine worn layers of `actor`. See [Inventory].
    ///
    /// Send after [Self::sync_clothing] on the same ordered channel. Empty
    /// lists and containers contribute no clothing condition data.
    ///
    /// # Errors
    ///
    /// Rejects an invalid online ID or unencodable layers.
    pub fn sync_visuals(&self, actor: OnlineId) -> Result<Vec<u8>, Error> {
        equipment::pristine_visuals(
            actor,
            self.layers().map(Clothing::pristine_condition),
            self.primary_tool(),
        )
        .map_err(|_| Error::Field)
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
            items: self.layers().map(Clothing::garment).collect(),
        }
        .encode()
        .map_err(|_| Error::Field)
    }
}

/// Constructs observer data once per character load.
impl Appearance {
    /// Returns the saved forename and surname for an authorized observer.
    ///
    /// Both names borrow the original descriptor. See [`crate::connected::RemotePlayer`].
    ///
    /// # Errors
    ///
    /// Rejects a malformed descriptor prefix or invalid names.
    pub fn names(&self) -> Result<(&str, &str), Error> {
        Descriptor::names(&self.visuals)
    }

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
