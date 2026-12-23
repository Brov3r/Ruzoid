//! Inventory, appearance and action messages for the direct Build 42 client.
//!
//! Decode only complete game envelopes. The caller supplies the sender and
//! checks inventory ownership, visibility and action permissions. Structural
//! validation grants no permission to execute a script or mutate world state.
//! Text, item fields and action arguments can contain private data.
//!
//! # Examples
//!
//! Decode a primary-hand clear request and build the observer's notification
//! after the world has accepted the change.
//!
//! ```
//! use protocol::{connected::OnlineId, equipment::{Packet, Source, empty_hands}};
//! let request = [0x86, 0, 19, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255];
//! let packet = Packet::decode(&request, Source::Client)?;
//! assert!(matches!(packet, Packet::EquipRequest { assigned: true, primary: None }));
//! let reply = Packet::Equip { player: OnlineId(4), primary: None };
//! assert_eq!(reply.encode()?, empty_hands(OnlineId(4))?);
//! # Ok::<(), protocol::equipment::Error>(())
//! ```

use crate::{connected::OnlineId, create::Reader, login};

mod decode;
mod encode;
/// Checks a complete primary-slot layer report against the worn projection.
pub(crate) use decode::matches_pristine;
/// Shared item framing for server additions to carried bags.
pub(crate) use encode::sized_item;
/// Source-derived server projections for empty slots and pristine layers.
pub(crate) use encode::{empty_clothing, pristine_visuals};

/// Maximum size of a reassembled equipment message accepted by this codec.
const LIMIT: usize = 16 * 1024;

/// Maximum number of worn layers or item groups per supported message.
const LIST_LIMIT: usize = 32;

/// Structural error without player or item data. See the [module example](crate::equipment).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Unexpected envelope or direction.
    #[error("unexpected equipment message")]
    Message,
    /// Truncated or excessive data or trailing bytes.
    #[error("invalid equipment message length")]
    Length,
    /// Invalid numeric value, identity, flag or string.
    #[error("invalid equipment field")]
    Field,
    /// Layout outside the verified subset.
    #[error("unsupported equipment variant")]
    Unsupported,
}

/// Converts shared string and appearance parsing failures into equipment errors.
impl From<login::Error> for Error {
    /// Maps missing or excessive bytes in `error` to a length failure.
    fn from(error: login::Error) -> Self {
        match error {
            login::Error::Length => Self::Length,
            _ => Self::Field,
        }
    }
}

/// Sender of a reassembled envelope. See the [module example](crate::equipment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A client reporting its primary character.
    Client,
    /// The server addressing a character by OnlineID.
    Server,
}

/// Character reference on the wire. See the [module example](crate::equipment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Actor {
    /// Slot zero of the authenticated connection.
    Primary,
    /// A server-selected character.
    Online(
        /// Identity allocated for this connection by the server.
        OnlineId,
    ),
}

/// Wire identity of an inventory instance. See the [module example](crate::equipment).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemId(
    /// Signed identity distinct from the minus-one empty-hand marker.
    pub i32,
);

/// Session-scoped action or transfer reference. See the [module example](crate::equipment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionId(
    /// Opaque byte echoed in replies.
    pub u8,
);

/// One verified primary-player `ISUnequipAction` request. See [Self::decode].
///
/// The caller checks that the item is currently equipped by the sender.
/// The server chooses a duration and rechecks ownership before completion.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Unequip {
    /// Nonzero reference for cancellation and both timed replies.
    pub action: ActionId,
    /// Instance in the requesting character's primary inventory.
    pub item: ItemId,
}

/// One verified primary-player `ISWearClothing` request. See [Self::decode].
///
/// The server resolves the item and its body location before deciding.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Wear {
    /// Nonzero reference for cancellation and both timed replies.
    pub action: ActionId,
    /// Instance in the requesting character's primary inventory.
    pub item: ItemId,
}

/// Requested hand occupancy in a timed action. See [Equip::decode].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hand {
    /// Equip the primary slot.
    Primary,
    /// Equip the secondary slot.
    Secondary,
    /// Use a single item in both slots.
    Both,
}

/// One verified `ISEquipWeaponAction` request. See [Self::decode].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Equip {
    /// Nonzero reference for cancellation and both timed replies.
    pub action: ActionId,
    /// Instance in the requesting character's primary inventory.
    pub item: ItemId,
    /// Intended occupancy, subject to server-side item restrictions.
    pub hand: Hand,
}

/// Target of a furniture cursor action. See [Furniture::decode].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FurnitureMode {
    /// Convert a stationary object to a carried item.
    Pickup(
        /// Nonnegative index in the source square's object list.
        i16,
    ),
    /// Change the facing of a stationary object.
    Rotate(
        /// Nonnegative index in the source square's object list.
        i16,
    ),
    /// Create a stationary object from a carried item.
    Place(
        /// Instance in the requesting player's root inventory.
        ItemId,
    ),
}

/// Source-derived `ISMoveablesAction` cursor request. See [Self::decode].
///
/// The sprite and facing borrow the input. Matching the original object or
/// item, checking reach and ensuring containers are empty require server state.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Furniture<'a> {
    /// Nonzero session reference for the timed exchange.
    pub action: ActionId,
    /// Source tile for pickup or rotation, destination for placement, in X, Y, Z order.
    pub square: [i32; 3],
    /// Requested operation with the corresponding object or item identity.
    pub mode: FurnitureMode,
    /// Original sprite key before the client's choice of facing.
    pub sprite: &'a str,
    /// Requested cardinal face, absent when the cursor found no matching face.
    pub direction: Option<&'a str>,
}

/// Both directions of ID 19 including repeated hand-item visuals.
///
/// Identical primary and secondary values represent one shared item.
/// An item with a saved visual carries a matching second copy on the wire.
/// A report alone never grants ownership of either item.
///
/// # Examples
///
/// ```
/// use protocol::equipment::{Hands, ItemId, Source};
/// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
///     "/tests/fixtures/equipment/hands-shared-report.bin"));
/// let report = Hands::decode(body, Source::Client)?;
/// assert!(matches!(report, Hands::Report {
///     primary: Some(ItemId(700)), secondary: Some(ItemId(700)), ..
/// }));
/// assert_eq!(report.encode()?, body);
/// # Ok::<(), protocol::equipment::Error>(())
/// ```
#[derive(Clone, Copy, PartialEq)]
pub enum Hands<'a> {
    /// Client acknowledgment with inventory instance IDs.
    Report {
        /// True for local slot zero. An unassigned clear cannot authorize a change.
        assigned: bool,
        /// Primary instance, or absent for an empty slot.
        primary: Option<ItemId>,
        /// Secondary instance, or absent for an empty slot.
        secondary: Option<ItemId>,
    },
    /// Authoritative hand state with borrowed item data.
    State {
        /// Character whose hand state has changed.
        player: OnlineId,
        /// Primary item, or absent for an empty slot.
        primary: Option<Item<'a>>,
        /// Secondary item, or absent for an empty slot.
        secondary: Option<Item<'a>>,
    },
}

/// Dictionary-backed version-253 item. See the [module example](crate::equipment).
///
/// The borrowed payload has already passed framing checks. Its interpretation
/// requires a matching item definition. Do not trust it as a grant of ownership.
#[derive(Clone, Copy, PartialEq)]
pub struct Item<'a> {
    /// Nonnegative index in the current world dictionary.
    pub registry: i16,
    /// Instance identity.
    pub id: ItemId,
    /// Opaque fields following the instance ID, borrowed from the input.
    pub fields: &'a [u8],
}

/// A group serialized once with up to two identities. See the [module example](crate::equipment).
#[derive(Clone, Copy, PartialEq)]
pub struct Group<'a> {
    /// First instance and shared borrowed item fields.
    pub item: Item<'a>,
    /// Second instance of the same kind, if present.
    pub second: Option<ItemId>,
}

/// A worn item from a SyncClothing list. See the [module example](crate::equipment).
#[derive(Clone, Copy, PartialEq)]
pub struct Garment<'a> {
    /// Stable instance in the actor's inventory.
    pub id: ItemId,
    /// Full item type borrowed from the envelope.
    pub kind: &'a str,
    /// Body location borrowed from the envelope.
    pub location: &'a str,
    /// Texture choice or minus one.
    pub texture: i32,
    /// Base texture or minus one.
    pub base: i32,
    /// Unit-range red, green, blue and alpha components.
    pub tint: [f32; 4],
}

/// Container location as observed on the wire. See the [module example](crate::equipment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    /// Inventory of the referenced character.
    Inventory(
        /// Character who owns this inventory.
        Actor,
    ),
    /// Storage in an object on a loaded square.
    Object {
        /// X, Y and floor in tiles.
        square: [i32; 3],
        /// Nonnegative object index in the square.
        object: i16,
        /// Nonnegative container index on the object.
        index: i16,
    },
    /// A body on a loaded square, observed in server additions.
    Body {
        /// X, Y and floor in tiles.
        square: [i32; 3],
        /// Nonnegative body index.
        index: i16,
    },
    /// Single floor square as the destination of a drop.
    Floor(
        /// X, Y and floor in tiles.
        [i32; 3],
    ),
}

/// Phase of a single-item transaction. See the [module example](crate::equipment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Client asks the server to move the item.
    Request,
    /// Server accepted a transfer.
    Accepted(
        /// Nonnegative server duration in milliseconds.
        i64,
    ),
    /// Server finished a transfer.
    Done(
        /// Nonnegative server duration in milliseconds.
        i64,
    ),
}

/// A checked inventory or action message. See the [module example](crate::equipment).
///
/// Borrowed fields share the input lifetime. Construct a new variant from
/// authoritative state for replies. Never echo untrusted client data directly.
#[derive(PartialEq)]
pub enum Packet<'a> {
    /// Version-253 appearance snapshot, ID 16.
    HumanVisual {
        /// Character represented by the appearance.
        actor: Actor,
        /// Encoded HumanVisual without a version prefix.
        visual: &'a [u8],
    },
    /// Worn inventory list, ID 17.
    Clothing {
        /// Character wearing these items.
        actor: Actor,
        /// Ordered garments without extra tailoring patches.
        items: Vec<Garment<'a>>,
    },
    /// Material condition by clothing layer, ID 18.
    Visuals {
        /// Character whose clothing order defines the layers.
        actor: Actor,
        /// Validated 230-byte clothing records, one per layer.
        layers: &'a [[u8; 230]],
        /// Held weapon identity and blood level, if present.
        weapon: Option<(ItemId, f32)>,
    },
    /// Local hand selection, ID 19. Use [Hands] for both slots.
    EquipRequest {
        /// True for slot zero. An unassigned clear must not affect a player.
        assigned: bool,
        /// Requested primary item, or empty hands. Secondary is always empty.
        primary: Option<ItemId>,
    },
    /// Server hand notification, ID 19. Use [Hands] for both slots.
    Equip {
        /// Character whose hands have changed.
        player: OnlineId,
        /// Primary hand item, or empty hands. Secondary is always empty.
        primary: Option<Item<'a>>,
    },
    /// Single-item transaction, ID 120.
    Transfer {
        /// Session-local transaction.
        action: ActionId,
        /// Request or server result.
        phase: Phase,
        /// Owner of the inventory endpoint.
        actor: Actor,
        /// Item being moved.
        item: ItemId,
        /// Current container.
        from: Container,
        /// Requested destination.
        to: Container,
    },
    /// Stop the primary player's current action, ID 121.
    Cancel(
        /// Session-local reference of the action to stop.
        ActionId,
    ),
    /// Timed action request, ID 122.
    TimedRequest {
        /// Session-local action reference.
        action: ActionId,
        /// Borrowed action type.
        kind: &'a str,
        /// Borrowed action name.
        name: &'a str,
        /// Bounded typed network table, including the entry count.
        arguments: &'a [u8],
    },
    /// Timed action acceptance or completion, ID 122.
    TimedResult {
        /// Reference matching the request.
        action: ActionId,
        /// Server-assigned OnlineID of the character performing the action.
        player: OnlineId,
        /// Server milliseconds on acceptance, or the minus-one sentinel. Absent on completion.
        duration: Option<i64>,
    },
    /// Server additions to an inventory or world container, ID 125.
    Add {
        /// Destination container.
        target: Container,
        /// Bounded groups of dictionary-backed item records. Only a stationary
        /// object may receive zero groups, which leaves existing items intact.
        groups: Vec<Group<'a>>,
    },
    /// Single-item removal by the server, ID 126.
    Remove {
        /// Container holding the removed item.
        target: Container,
        /// Instance to remove.
        item: ItemId,
    },
    /// Inventory update for an item without a sharpness field, ID 149.
    ItemFields {
        /// Owner of the player inventory.
        actor: Actor,
        /// Existing item to update.
        item: ItemId,
        /// Checked field block after the item ID, including mod data.
        fields: &'a [u8],
    },
}

/// Builds the server rejection of a timed `action` for `player`.
///
/// Send this complete ID 122 only to the actor on reliable ordered channel
/// one. The reference belongs to a timed action, never an item transfer.
///
/// # Errors
///
/// Rejects a zero reference or an OnlineID outside 0 through 1023.
///
/// # Examples
///
/// ```
/// use protocol::{connected::OnlineId, equipment::{ActionId, reject_action}};
/// let rejected = reject_action(ActionId(9), OnlineId(4))?;
/// assert_eq!(&rejected, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
///     "/tests/fixtures/equipment/rejected.bin")));
/// # Ok::<(), protocol::equipment::Error>(())
/// ```
pub fn reject_action(action: ActionId, player: OnlineId) -> Result<[u8; 7], Error> {
    if action.0 == 0 || !(0..1024).contains(&player.0) {
        return Err(Error::Field);
    }
    let [hi, lo] = player.0.to_be_bytes();
    Ok([0x86, 0, 122, action.0, 0, hi, lo])
}

/// Builds an observer notification that both hands of `id` are empty.
///
/// Returns the complete seven-byte server message for reliable ordered
/// channel zero. See the [module example](crate::equipment).
///
/// # Errors
///
/// Rejects a character outside the OnlineID range 0 through 1023.
pub fn empty_hands(id: OnlineId) -> Result<[u8; 7], Error> {
    if !(0..1024).contains(&id.0) {
        return Err(Error::Field);
    }
    let [hi, lo] = id.0.to_be_bytes();
    Ok([0x86, 0, 19, hi, lo, 0, 0])
}
