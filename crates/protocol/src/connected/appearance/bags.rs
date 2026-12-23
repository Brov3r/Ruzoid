//! Canonical server-issued schoolbags and bounded ownership changes.
//!
//! The single-instance group format has identical framing at the root and
//! inside a bag. Moving a complete group therefore preserves the save size.
//! Only the affected ancestors need new item records.

use super::{
    Arc, Clothing, Definitions, Error, Inventory, ItemId, MAX_SAVE, Reader, Record, Writer,
};

/// Short script type, distinct from the case-sensitive clothing asset.
pub(super) const KEY: &str = "Bag_Schoolbag";
/// Qualified ItemVisual type in a version-253 save.
const KIND: &str = "Base.Bag_Schoolbag";
/// Clothing asset with the four texture choices from the schoolbag definition.
const ASSET: &str = "Bag_SchoolBag";
/// Body location for wearable schoolbags.
const SLOT: &str = "base:back";
/// Maximum number of instances per character, including all descendants.
const MAX_ITEMS: usize = 32;
/// Maximum number of containers in any root-to-leaf path.
const MAX_DEPTH: u8 = 2;
/// Maximum item bytes accepted by both the addition and floor codecs.
pub(super) const MAX_RECORD: usize = 4096;
/// Unequipped weight units available inside the bag.
const CAPACITY: i32 = 15;

/// Immutable children and validated subtree metadata shared by staged changes.
pub(super) struct Bag {
    /// Direct children in group order.
    children: Vec<Clothing>,
    /// Descendant identities in preorder, excluding the owning bag.
    descendants: Box<[ItemId]>,
    /// Full unequipped weight including the bag, in tenths of a unit.
    weight: u16,
    /// Number of bag levels including this container.
    height: u8,
}

/// Validates positive unique `ids` across one tree or a complete character.
///
/// The local limit allows a small stack scan without allocating a hash table.
///
/// # Errors
///
/// Rejects a repeated or nonpositive ID and more than 32 instances.
pub(super) fn validate(ids: impl Iterator<Item = ItemId>) -> Result<(), Error> {
    let mut seen = [ItemId(0); MAX_ITEMS];
    for (index, id) in ids.enumerate() {
        let (previous, rest) = seen.split_at_mut_checked(index).ok_or(Error::Length)?;
        let slot = rest.first_mut().ok_or(Error::Length)?;
        if id.0 <= 0 || previous.contains(&id) {
            return Err(Error::Field);
        }
        *slot = id;
    }
    Ok(())
}

/// Reads single-instance groups from `reader` at `depth` using `definitions`.
///
/// # Errors
///
/// Rejects excessive group counts, unsupported multiplicities, invalid
/// sizes or malformed child records. The caller verifies sibling identities.
pub(super) fn groups(
    reader: &mut Reader<'_>,
    definitions: &Definitions,
    depth: u8,
) -> Result<Vec<Clothing>, Error> {
    let count = reader.count(MAX_ITEMS)?;
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        if reader.int()? != 1 {
            return Err(Error::Field);
        }
        let size = usize::try_from(reader.int()?).map_err(|_| Error::Length)?;
        items.push(Clothing::parse(reader.bytes(size)?, definitions, depth)?);
    }
    Ok(items)
}

/// Resolves the canonical schoolbag dictionary ID in `definitions`.
///
/// # Errors
///
/// Rejects a missing type, invalid registry index or incompatible asset or slot.
fn registry(definitions: &Definitions) -> Result<i16, Error> {
    let (registry, asset, slot) = definitions.clothing.get(KEY).ok_or(Error::Field)?;
    if *registry < 0 || asset != ASSET || slot != SLOT {
        return Err(Error::Field);
    }
    Ok(*registry)
}

/// Writes the constant bag fields up to the group count for `id` and `registry`.
///
/// Returns the prefix and the exact ItemVisual length for public wear updates.
///
/// # Errors
///
/// Rejects an invalid instance identity or unencodable type string.
fn prefix(id: ItemId, registry: i16) -> Result<(Writer, usize), Error> {
    if id.0 <= 0 {
        return Err(Error::Field);
    }
    let mut w = Writer::default();
    w.0.extend(registry.to_be_bytes());
    w.0.push(0xff);
    w.int(id.0);
    w.0.push(0x48);
    let visual_start = w.0.len();
    w.0.push(0x0d);
    w.utf(KIND)?;
    w.utf("")?;
    w.utf(ASSET)?;
    w.0.extend([255, 255, 255, 0]);
    w.0.extend([0; 10]);
    let visual_len = w.0.len() - visual_start;
    w.int(0x0200_0000);
    w.int(-1);
    w.int(70);
    w.utf(KEY)?;
    w.0.push(1);
    Ok((w, visual_len))
}

/// Reads a canonical bag `record` with `id` at `depth` using `definitions`.
///
/// # Errors
///
/// Rejects a third level before recursion, forged headers or capacity,
/// unsupported children, inconsistent identities or trailing bytes.
pub(super) fn decode(
    record: &[u8],
    id: ItemId,
    definitions: &Definitions,
    depth: u8,
) -> Result<Clothing, Error> {
    if depth >= MAX_DEPTH {
        return Err(Error::Length);
    }
    let registry = registry(definitions)?;
    let (header, _) = prefix(id, registry)?;
    let mut reader = Reader(
        record
            .strip_prefix(header.0.as_slice())
            .ok_or(Error::Field)?,
    );
    let children = groups(&mut reader, definitions, depth + 1)?;
    if reader.bytes(1)? != [0] || reader.int()? != CAPACITY || !reader.0.is_empty() {
        return Err(Error::Field);
    }
    assemble(id, registry, false, children)
}

/// Produces a validated schoolbag with `id`, `registry`, `equipped` status and `children`.
///
/// All budgets include descendants. The absence of equipped children keeps
/// worn and hand references confined to root groups.
///
/// # Errors
///
/// Rejects duplicates, equipped children, cartons and excessive weight, depth, count or size.
fn assemble(
    id: ItemId,
    registry: i16,
    equipped: bool,
    children: Vec<Clothing>,
) -> Result<Clothing, Error> {
    let ids = children.iter().flat_map(Clothing::ids);
    validate(std::iter::once(id).chain(ids))?;
    let mut weight = 0u16;
    let mut height = 1;
    let (mut w, visual_len) = prefix(id, registry)?;
    w.0.extend(
        i16::try_from(children.len())
            .map_err(|_| Error::Length)?
            .to_be_bytes(),
    );
    for child in &children {
        if child.equipped || child.carton_sprite().is_some() {
            return Err(Error::Field);
        }
        weight += child.weight();
        if let Some(bag) = &child.record.bag {
            height = height.max(bag.height + 1);
        }
        let record = child.record();
        if i32::from(weight) > 10 * CAPACITY
            || height > MAX_DEPTH
            || w.0.len() + 8 + record.len() + 5 > MAX_RECORD
        {
            return Err(Error::Length);
        }
        w.int(1);
        w.int(i32::try_from(record.len()).map_err(|_| Error::Length)?);
        w.0.extend(record);
    }
    w.0.push(0);
    w.int(CAPACITY);
    let bag = Bag {
        descendants: children.iter().flat_map(Clothing::ids).collect(),
        weight: weight + 10,
        height,
        children,
    };
    Ok(Clothing {
        equipped,
        record: Arc::new(Record {
            id,
            registry,
            fields: w.0.get(7..).ok_or(Error::Length)?.to_vec(),
            bytes: w.0,
            visual_len,
            kind: KIND.to_owned(),
            location: SLOT.to_owned(),
            textures: [-1, 0],
            rgb: [255; 3],
            bag: Some(Box::new(bag)),
        }),
    })
}

/// Immutable ownership and projection of one wearable container.
impl Clothing {
    /// Issues an empty schoolbag with a reserved positive `id` using trusted `definitions`.
    ///
    /// The caller reserves the identity across the world before publishing it.
    ///
    /// # Errors
    ///
    /// Rejects an invalid instance ID or missing or incompatible schoolbag metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, Definitions}, equipment::ItemId};
    /// let mut definitions = Definitions::default();
    /// definitions.clothing.insert("Bag_Schoolbag".into(),
    ///     (43, "Bag_SchoolBag".into(), "base:back".into()));
    /// let bag = Clothing::schoolbag(ItemId(3), &definitions)?;
    /// assert!(bag.is_bag());
    /// assert_eq!(bag.ids().collect::<Vec<_>>(), [ItemId(3)]);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn schoolbag(id: ItemId, definitions: &Definitions) -> Result<Self, Error> {
        assemble(id, registry(definitions)?, false, Vec::new())
    }

    /// Returns whether this item owns container state. See [`Self::schoolbag`].
    pub fn is_bag(&self) -> bool {
        self.record.bag.is_some()
    }

    /// Yields this ID and all descendant IDs in preorder. See [`Self::schoolbag`].
    pub fn ids(&self) -> impl Iterator<Item = ItemId> {
        std::iter::once(self.id()).chain(
            self.record
                .bag
                .iter()
                .flat_map(|bag| bag.descendants.iter().copied()),
        )
    }

    /// Builds a public hand projection with no private bag contents.
    ///
    /// # Errors
    ///
    /// Propagates failure to serialize the empty container.
    pub(super) fn emptied(&self) -> Result<Self, Error> {
        if self.is_bag() {
            assemble(self.id(), self.record.registry, self.equipped, Vec::new())
        } else {
            Ok(self.clone())
        }
    }

    /// Returns unequipped weight in tenths from the supported scripts and Item default.
    fn weight(&self) -> u16 {
        if let Some(bag) = &self.record.bag {
            return bag.weight;
        }
        match self.record.kind.as_str() {
            "Base.Socks_Long"
            | "Base.Socks_Ankle"
            | "Base.Glasses_Cosmetic_Normal"
            | "Base.Glasses_Reading"
            | "Base.Necklace_Crucifix" => 1,
            "Base.Belt2" => 2,
            "Base.Hat_GolfHat" | "Base.Hat_Visor_WhiteTINT" => 3,
            "Base.Hat_BaseballCap"
            | "Base.Hat_BaseballCapTINT"
            | "Base.Hat_BucketHat"
            | "Base.Hat_Fedora" => 5,
            other => other
                .strip_prefix("Base.")
                .and_then(super::household_weight)
                .unwrap_or(10),
        }
    }

    /// Finds the first bag with `id` at or below this root.
    fn find_bag(&self, id: ItemId) -> Option<&Bag> {
        let bag = self.record.bag.as_ref()?;
        if self.id() == id {
            return Some(bag);
        }
        bag.children.iter().find_map(|child| child.find_bag(id))
    }

    /// Rebuilds the path to `target` with `change` applied to its direct children.
    ///
    /// # Errors
    ///
    /// Rejects missing or non-container targets, missing removals and any
    /// invalid ancestor. The original shared records remain unchanged.
    fn changed(&self, target: ItemId, change: Change) -> Result<Self, Error> {
        let bag = self.record.bag.as_ref().ok_or(Error::Field)?;
        let mut children = bag.children.clone();
        if self.id() == target {
            match change {
                Change::Add(child) => children.push(child),
                Change::Remove(id) => {
                    let index = children
                        .iter()
                        .position(|child| child.id() == id)
                        .ok_or(Error::Index)?;
                    children.remove(index);
                }
            }
        } else {
            let parent = children
                .iter_mut()
                .find(|child| child.ids().any(|id| id == target))
                .ok_or(Error::Index)?;
            *parent = parent.changed(target, change)?;
        }
        assemble(self.id(), self.record.registry, self.equipped, children)
    }
}

/// One private edit applied at a single verified container.
enum Change {
    /// Add an unequipped root with all descendants.
    Add(
        /// Complete immutable item tree.
        Clothing,
    ),
    /// Remove a direct child with all descendants.
    Remove(
        /// Required direct child identity.
        ItemId,
    ),
}

/// Bounded edits of a server-owned character inventory.
impl Inventory {
    /// Yields every owned ID in group order, visiting a bag before its children.
    /// See [`Self::move_to_bag`].
    pub fn ids(&self) -> impl Iterator<Item = ItemId> {
        self.items.iter().flat_map(Clothing::ids)
    }

    /// Returns `item` only when it is a direct child of the owned `bag`.
    ///
    /// The bag itself may be nested. See [`Self::move_to_bag`].
    pub fn in_bag(&self, bag: ItemId, item: ItemId) -> Option<&Clothing> {
        self.items
            .iter()
            .find_map(|root| root.find_bag(bag))?
            .children
            .iter()
            .find(|child| child.id() == item)
    }

    /// Replaces the owning root only after applying `change` to `bag` succeeds.
    ///
    /// # Errors
    ///
    /// Rejects an unknown path or a failed subtree validation.
    fn edit_bag(&mut self, bag: ItemId, change: Change) -> Result<(), Error> {
        let root = self
            .items
            .iter_mut()
            .find(|root| root.ids().any(|id| id == bag))
            .ok_or(Error::Index)?;
        *root = root.changed(bag, change)?;
        Ok(())
    }

    /// Moves a root `item` and its descendants into an owned `bag`.
    ///
    /// Either bag level can receive items. The bag can remain worn or held.
    /// The operation preserves the character size and every instance ID.
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged for a missing endpoint, an equipped
    /// source, a carton, a cycle, excessive nesting or an overfull container.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::Inventory, equipment::ItemId, login::Error};
    /// fn store(inventory: &mut Inventory, bag: ItemId, item: ItemId) -> Result<(), Error> {
    ///     inventory.move_to_bag(bag, item)?;
    ///     assert!(inventory.get(item).is_none());
    ///     assert!(inventory.in_bag(bag, item).is_some());
    ///     assert!(inventory.ids().any(|id| id == item));
    ///     inventory.move_from_bag(bag, item)?;
    ///     assert!(inventory.get(item).is_some());
    ///     Ok(())
    /// }
    /// ```
    pub fn move_to_bag(&mut self, bag: ItemId, item: ItemId) -> Result<(), Error> {
        let source = self.get(item).ok_or(Error::Index)?;
        if source.equipped || self.held(item) || source.ids().any(|id| id == bag) {
            return Err(Error::Field);
        }
        self.edit_bag(bag, Change::Add(source.clone()))?;
        self.items.retain(|root| root.id() != item);
        Ok(())
    }

    /// Returns a direct child `item` of `bag` to the root, unequipped.
    /// See [`Self::move_to_bag`].
    ///
    /// # Errors
    ///
    /// A missing bag or child leaves the inventory unchanged.
    pub fn move_from_bag(&mut self, bag: ItemId, item: ItemId) -> Result<(), Error> {
        let child = self.take_from_bag(bag, item)?;
        self.items.push(child);
        Ok(())
    }

    /// Detaches `item` from its immediate `bag` for an authorized transfer.
    ///
    /// Returns the complete item tree. Stage this on a clone until persistence
    /// succeeds. See [`Self::move_to_bag`].
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged if either endpoint is absent or the
    /// item belongs to a different container.
    pub fn take_from_bag(&mut self, bag: ItemId, item: ItemId) -> Result<Clothing, Error> {
        let child = self.in_bag(bag, item).ok_or(Error::Index)?.clone();
        self.edit_bag(bag, Change::Remove(item))?;
        Ok(child)
    }

    /// Adds an authorized external `item` and its descendants to an owned `bag`.
    ///
    /// The caller verifies the item comes from the same world and removes
    /// its previous location atomically. See [`Self::move_to_bag`].
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged on an unknown bag, a duplicate ID,
    /// an equipped item, a carton or any exceeded size, count, weight or depth bound.
    pub fn insert_into_bag(&mut self, bag: ItemId, item: Clothing) -> Result<(), Error> {
        validate(self.ids().chain(item.ids()))?;
        if self.size() + 8 + item.record().len() > MAX_SAVE {
            return Err(Error::Length);
        }
        self.edit_bag(bag, Change::Add(item))
    }

    /// Borrows the direct children of an independent floor `bag` for its lifetime.
    ///
    /// The two trees already satisfy their own budgets. Applying the character
    /// count limit to their union would reject legal transfers from a full pack.
    ///
    /// # Errors
    ///
    /// Rejects a worn or non-container root and any shared identity, including
    /// descendants unrelated to the requested move.
    fn ground_contents<'a>(&self, bag: &'a Clothing) -> Result<&'a [Clothing], Error> {
        let contents = bag.record.bag.as_ref().ok_or(Error::Field)?;
        if bag.equipped
            || self
                .ids()
                .any(|id| id == bag.id() || contents.descendants.contains(&id))
        {
            return Err(Error::Field);
        }
        Ok(&contents.children)
    }

    /// Moves an unequipped root `item` and its descendants into a floor `bag`.
    ///
    /// The caller checks access to the floor record in the same world and
    /// commits both snapshots together. The bag keeps its own identity.
    ///
    /// # Errors
    ///
    /// Leaves both owners unchanged on a missing, worn or held source, a carton,
    /// a worn or invalid destination, shared IDs or a bag exceeding its size, count,
    /// depth or weight limit.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, Inventory}, equipment::ItemId, login::Error};
    /// fn store_and_retrieve(owner: &mut Inventory, bag: &mut Clothing, item: ItemId)
    ///     -> Result<(), Error>
    /// {
    ///     owner.deposit_on_ground(bag, item)?;
    ///     assert!(owner.get(item).is_none());
    ///     assert!(bag.ids().any(|id| id == item));
    ///     owner.withdraw_from_ground(bag, item)?;
    ///     assert!(owner.get(item).is_some());
    ///     Ok(())
    /// }
    /// ```
    pub fn deposit_on_ground(&mut self, bag: &mut Clothing, item: ItemId) -> Result<(), Error> {
        let source = self.get(item).ok_or(Error::Index)?;
        if source.equipped || self.held(item) {
            return Err(Error::Field);
        }
        self.ground_contents(bag)?;
        let next = bag.changed(bag.id(), Change::Add(source.clone()))?;
        self.items.retain(|root| root.id() != item);
        *bag = next;
        Ok(())
    }

    /// Appends a direct child `item` of a floor `bag` to the inventory root.
    ///
    /// The transferred subtree remains intact and unequipped. Apply the same
    /// authorization and persistence rules as in [`Self::deposit_on_ground`].
    ///
    /// # Errors
    ///
    /// Leaves both owners unchanged for a missing direct child, worn or invalid
    /// container, shared IDs or a character exceeding the count or save limit.
    pub fn withdraw_from_ground(&mut self, bag: &mut Clothing, item: ItemId) -> Result<(), Error> {
        let child = self
            .ground_contents(bag)?
            .iter()
            .find(|child| child.id() == item)
            .ok_or(Error::Index)?;
        let next = bag.changed(bag.id(), Change::Remove(item))?;
        self.insert(child.clone())?;
        *bag = next;
        Ok(())
    }

    /// Moves a direct child `item` of `from` into distinct bag `to`.
    ///
    /// Both bags must belong to this character. Staging permits moving
    /// between two levels of the same tree. See [`Self::move_to_bag`].
    ///
    /// # Errors
    ///
    /// Leaves the inventory unchanged for a missing endpoint, equal bags,
    /// a cycle, excessive nesting or an overfull destination.
    pub fn move_between_bags(
        &mut self,
        from: ItemId,
        to: ItemId,
        item: ItemId,
    ) -> Result<(), Error> {
        if from == to {
            return Err(Error::Field);
        }
        let mut staged = self.clone();
        let child = staged.take_from_bag(from, item)?;
        staged.insert_into_bag(to, child)?;
        *self = staged;
        Ok(())
    }
}
