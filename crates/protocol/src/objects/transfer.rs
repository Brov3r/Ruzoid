//! Ordered single-item transfers involving loose objects, carried bags and dropped bags.

use super::{Error, OnlineId, Reader, Square, Writer, take};
use crate::equipment::{self, ActionId, Item, ItemId, Phase};

/// Reads the action reference, entry ID or sentinel and remaining fields of `body`.
///
/// # Errors
///
/// Rejects a truncated header, wrong packet, zero reference, non-primary
/// actor, unexpected transaction state or entry count other than one.
fn request(body: &[u8]) -> Result<(ActionId, i32, Reader<'_>), Error> {
    let mut r = Reader(body.strip_prefix(&[0x86, 0, 120]).ok_or(Error::Message)?);
    let [reference, state, slot_hi, slot_lo] = take(&mut r.0)?;
    if reference == 0 || (state, slot_hi, slot_lo) != (1, 0, 0) || r.int()? != 1 {
        return Err(Error::Field);
    }
    Ok((ActionId(reference), r.int()?, r))
}

/// Builds an ordered reply for `action` by `player` carrying `entry` and `phase`.
///
/// The `endpoints` callback writes source and destination once between
/// the entry and the duration in milliseconds.
///
/// # Errors
///
/// Rejects invalid identities, a non-server phase, negative milliseconds
/// or invalid endpoint data. No partial message is returned.
fn reply(
    action: ActionId,
    player: OnlineId,
    entry: i32,
    phase: Phase,
    endpoints: impl FnOnce(&mut Writer) -> Result<(), Error>,
) -> Result<Vec<u8>, Error> {
    let (state, duration) = match phase {
        Phase::Accepted(ms) => (2, ms),
        Phase::Done(ms) => (3, ms),
        Phase::Request => return Err(Error::Message),
    };
    if action.0 == 0 || !(0..1024).contains(&player.0) || duration < 0 {
        return Err(Error::Field);
    }
    let mut w = Writer(Vec::with_capacity(42));
    w.0.extend([0x86, 0, 120, action.0, state]);
    w.0.extend(player.0.to_be_bytes());
    w.int(1);
    w.int(entry);
    endpoints(&mut w)?;
    w.0.push(4);
    w.0.extend(duration.to_be_bytes());
    Ok(w.0)
}

/// Encodes a refusal or cancellation of the session's `action`, ID 120.
///
/// # Errors
///
/// Rejects a zero reference.
///
/// # Examples
///
/// See [`transfer_rejection`].
pub fn reject_transfer(action: ActionId) -> Result<[u8; 5], Error> {
    if action.0 == 0 {
        return Err(Error::Field);
    }
    Ok([0x86, 0, 120, action.0, 0])
}

/// Reads a complete five-byte rejection `body` in either direction.
///
/// # Errors
///
/// Rejects the wrong state, length, packet ID or zero reference.
///
/// # Examples
///
/// ```
/// use protocol::{equipment::ActionId, objects::{reject_transfer, transfer_rejection}};
/// let body = reject_transfer(ActionId(9))?;
/// assert_eq!(transfer_rejection(&body)?, ActionId(9));
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn transfer_rejection(body: &[u8]) -> Result<ActionId, Error> {
    match body {
        [0x86, 0, 120, reference @ 1..=255, 0] => Ok(ActionId(*reference)),
        _ => Err(Error::Message),
    }
}

/// Origin of a direct [`BagDeposit`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DepositSource {
    /// Immediate parent of the moving instance.
    Bag(
        /// Carried container item ID.
        ItemId,
    ),
    /// Loose item on a known square.
    Floor(
        /// Position of the world object before removal.
        Square,
    ),
}

/// One direct transfer to a carried container. See [`Self::decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BagDeposit {
    /// Validated kind-8 endpoint, also used to build the private addition.
    destination: BagTransfer,
    /// Instance origin, verified against live state by the caller.
    source: DepositSource,
}

/// Source-derived single-entry deposits without an intermediate root addition.
impl BagDeposit {
    /// Decodes a primary-slot `body` for two bags or one loose world item.
    ///
    /// The caller validates ancestry, visibility, reach and capacity.
    ///
    /// # Errors
    ///
    /// Rejects missing or equal identities, invalid squares, extra bytes,
    /// options, other slots and unsupported routes.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{ItemId, Phase}, objects::{BagDeposit, DepositSource}};
    /// let body = [134,0,120,1,1,0,0,0,0,0,1,0,0,0,5,8,0,0,0,0,0,6,8,0,0,0,0,0,7,0];
    /// let deposit = BagDeposit::decode(&body)?;
    /// assert_eq!(deposit.source(), DepositSource::Bag(ItemId(6)));
    /// assert_eq!(deposit.destination().bag, ItemId(7));
    /// assert_eq!(deposit.reply(OnlineId(4), Phase::Done(720))?.len(), 38);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let (action, entry, mut r) = request(body)?;
        let (source, item) = match take::<1>(&mut r.0)? {
            [8] if entry != -1 && take::<2>(&mut r.0)? == [0, 0] => {
                let origin = ItemId(r.int()?);
                if origin.0 == -1 || origin.0 == entry {
                    return Err(Error::Field);
                }
                (DepositSource::Bag(origin), ItemId(entry))
            }
            [2] if entry == -1 => (
                DepositSource::Floor(Square::read(&mut r)?),
                ItemId(r.int()?),
            ),
            _ => return Err(Error::Field),
        };
        if take::<3>(&mut r.0)? != [8, 0, 0] {
            return Err(Error::Field);
        }
        let bag = ItemId(r.int()?);
        if r.0 != [0] || source == DepositSource::Bag(bag) {
            return Err(Error::Field);
        }
        let destination = BagTransfer {
            action,
            item,
            bag,
            route: BagRoute::Store,
        };
        destination.validate()?;
        Ok(Self {
            destination,
            source,
        })
    }

    /// Returns the immediate origin. See [`Self::decode`].
    pub fn source(self) -> DepositSource {
        self.source
    }

    /// Returns the endpoint for [`BagTransfer::addition`]. See [`Self::decode`].
    pub fn destination(self) -> BagTransfer {
        self.destination
    }

    /// Returns the source endpoint for [`BagTransfer::removal`], absent
    /// when the world object itself must be removed. See [`Self::decode`].
    pub fn origin(self) -> Option<BagTransfer> {
        match self.source {
            DepositSource::Bag(bag) => Some(BagTransfer {
                bag,
                route: BagRoute::Retrieve,
                ..self.destination
            }),
            DepositSource::Floor(_) => None,
        }
    }

    /// Builds the server `phase` for `player`. See [`Self::decode`].
    ///
    /// # Errors
    ///
    /// Rejects an invalid online ID, request phase, square or negative duration.
    pub fn reply(self, player: OnlineId, phase: Phase) -> Result<Vec<u8>, Error> {
        let target = self.destination;
        let entry = if self.origin().is_some() {
            target.item.0
        } else {
            -1
        };
        reply(target.action, player, entry, phase, |w| {
            if let Some(origin) = self.origin() {
                origin.endpoint(w, player);
            } else if let DepositSource::Floor(square) = self.source {
                if matches!(phase, Phase::Accepted(_)) {
                    w.0.push(2);
                    square.write(w)?;
                    w.int(target.item.0);
                } else {
                    w.0.push(0);
                }
            }
            target.endpoint(w, player);
            Ok(())
        })
    }
}

/// Appends the root inventory reference of `player` to `w`.
fn inventory(w: &mut Writer, player: OnlineId) {
    w.0.push(7);
    w.0.extend(player.0.to_be_bytes());
}

/// Observed second endpoint of a [`BagTransfer`]. See [`BagTransfer::decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BagRoute {
    /// Move an instance from the primary inventory into the carried bag.
    Store,
    /// Move a child out of the bag into the primary inventory.
    Retrieve,
    /// Move a child out of the bag onto the floor.
    Drop(
        /// Target tile and floor.
        Square,
    ),
}

/// A transfer involving one carried container, game ID 120.
///
/// The request does not authenticate the actor or establish ownership.
/// See [`Self::decode`] for an example.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BagTransfer {
    /// Transaction reference scoped to the current session.
    pub action: ActionId,
    /// Child instance being moved.
    pub item: ItemId,
    /// Containing item's instance ID in the actor's inventory tree.
    pub bag: ItemId,
    /// Direction relative to the carried bag.
    pub route: BagRoute,
}

/// Verified carried-container requests and private replies.
impl BagTransfer {
    /// Decodes a complete primary-slot `body` without resolving the bag.
    ///
    /// The caller checks the current actor, ownership, ancestry, capacity,
    /// permissions and reach before accepting the transfer.
    ///
    /// # Errors
    ///
    /// Rejects invalid headers, missing or equal identities, unsupported
    /// endpoints, options, invalid coordinates, truncation and trailing data.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Item, Phase}, objects::{BagRoute, BagTransfer}};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/equipment/bag-put.bin"));
    /// let request = BagTransfer::decode(body)?;
    /// assert_eq!(request.route, BagRoute::Store);
    /// let player = OnlineId(4);
    /// let item = Item { id: request.item, registry: 17, fields: &[0; 217] };
    /// assert_eq!(request.reply(player, Phase::Accepted(288))?.len(), 34);
    /// assert_eq!(request.addition(player, item)?.len(), 244);
    /// # Ok::<(), protocol::equipment::Error>(())
    /// ```
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let (action, entry, mut r) = request(body)?;
        let (bag, route) = match take::<3>(&mut r.0)? {
            [7, 0, 0] => {
                if take::<3>(&mut r.0)? != [8, 0, 0] {
                    return Err(Error::Field);
                }
                (ItemId(r.int()?), BagRoute::Store)
            }
            [8, 0, 0] => {
                let bag = ItemId(r.int()?);
                let route = match take::<1>(&mut r.0)? {
                    [7] if take::<2>(&mut r.0)? == [0, 0] => BagRoute::Retrieve,
                    [9] => {
                        let square = Square::read(&mut r)?;
                        if take::<1>(&mut r.0)? != [0] {
                            return Err(Error::Field);
                        }
                        BagRoute::Drop(square)
                    }
                    _ => return Err(Error::Field),
                };
                (bag, route)
            }
            _ => return Err(Error::Field),
        };
        if r.0 != [0] {
            return Err(Error::Field);
        }
        let transfer = Self {
            action,
            item: ItemId(entry),
            bag,
            route,
        };
        transfer.validate()?;
        Ok(transfer)
    }

    /// Checks the shared identity and square constraints.
    ///
    /// # Errors
    ///
    /// Rejects zero references, missing or equal IDs and invalid drop targets.
    fn validate(self) -> Result<(), Error> {
        if self.action.0 == 0 || self.item.0 == -1 || self.bag.0 == -1 || self.item == self.bag {
            return Err(Error::Field);
        }
        if let BagRoute::Drop(square) = self.route {
            square.validate()?;
        }
        Ok(())
    }

    /// Appends the bag endpoint for `player` to `w`.
    fn endpoint(self, w: &mut Writer, player: OnlineId) {
        w.0.push(8);
        w.0.extend(player.0.to_be_bytes());
        w.int(self.bag.0);
    }

    /// Builds the server `phase` for `player`. See [`Self::decode`].
    ///
    /// Both endpoints remain present on completion, including for a drop.
    ///
    /// # Errors
    ///
    /// Rejects a client phase, negative milliseconds, invalid player, action
    /// or item references, self-containment and invalid target coordinates.
    pub fn reply(self, player: OnlineId, phase: Phase) -> Result<Vec<u8>, Error> {
        self.validate()?;
        reply(self.action, player, self.item.0, phase, |w| {
            if self.route == BagRoute::Store {
                inventory(w, player);
            }
            self.endpoint(w, player);
            match self.route {
                BagRoute::Store => {}
                BagRoute::Retrieve => inventory(w, player),
                BagRoute::Drop(square) => {
                    w.0.push(9);
                    square.write(w)?;
                    w.0.push(0);
                }
            }
            Ok(())
        })
    }

    /// Adds the authoritative `item` to the carried bag of `player` in ID 125.
    ///
    /// Send only after commit, following the inventory removal. The caller
    /// validates the dictionary definition and state. See [`Self::decode`].
    ///
    /// # Errors
    ///
    /// Rejects a non-store request, invalid or mismatched identities, negative
    /// registry key or item length outside 8 through 4096 bytes.
    pub fn addition(self, player: OnlineId, item: Item<'_>) -> Result<Vec<u8>, equipment::Error> {
        self.validate()?;
        if self.route != BagRoute::Store
            || !(0..1024).contains(&player.0)
            || item.id != self.item
            || item.registry < 0
            || item.fields.is_empty()
        {
            return Err(equipment::Error::Field);
        }
        let mut w = Writer(Vec::with_capacity(27 + item.fields.len().min(4089)));
        w.0.extend([0x86, 0, 125]);
        self.endpoint(&mut w, player);
        w.0.extend(1_i16.to_be_bytes());
        w.int(1);
        equipment::sized_item(&mut w.0, item)?;
        Ok(w.0)
    }

    /// Removes the transferred child from the carried bag of `player` in ID 126.
    ///
    /// Send only after commit, before inventory addition or floor insertion.
    /// See [`Self::decode`] for the corresponding request.
    ///
    /// # Errors
    ///
    /// Rejects a store request, invalid actor, action, item or square.
    pub fn removal(self, player: OnlineId) -> Result<Vec<u8>, Error> {
        self.validate()?;
        if self.route == BagRoute::Store || !(0..1024).contains(&player.0) {
            return Err(Error::Field);
        }
        let mut w = Writer(Vec::with_capacity(16));
        w.0.extend([0x86, 0, 126]);
        self.endpoint(&mut w, player);
        w.0.extend(1_i16.to_be_bytes());
        w.int(self.item.0);
        Ok(w.0)
    }
}

/// A direct transfer between a player's root inventory and a bag on the ground.
///
/// The source-derived layout is unverified in captures. See [Self::decode].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundBagTransfer {
    /// Nonzero transaction reference scoped to the current session.
    pub action: ActionId,
    /// Instance moved into or out of the bag.
    pub item: ItemId,
    /// Instance of the bag that stays on the square.
    pub bag: ItemId,
    /// Tile and floor containing the bag.
    pub square: Square,
    /// True for a deposit, false for retrieval into the root inventory.
    pub deposit: bool,
}

/// Source-derived ID 120 requests and replies for a single child.
impl GroundBagTransfer {
    /// Reads a primary-slot request from the complete game envelope `body`.
    ///
    /// The caller verifies reach, ownership, direct parentage and capacity.
    ///
    /// # Errors
    ///
    /// Rejects missing or extra bytes, unsupported routes or options, invalid
    /// identities and out-of-bounds squares. The whole-item pickup sentinel
    /// is handled separately by [Pickup].
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Item, Phase}, objects::GroundBagTransfer};
    /// let body = [134,0,120,1,1,0,0,0,0,0,1,0,0,0,5,7,0,0,2,0,0,0,10,0,0,0,12,0,0,0,0,6,0];
    /// let deposit = GroundBagTransfer::decode(&body)?;
    /// assert!(deposit.deposit);
    /// let item = Item { id: deposit.item, registry: 17, fields: &[0] };
    /// assert_eq!(deposit.update(item)?.len(), 35);
    /// assert_eq!(deposit.reply(OnlineId(4), Phase::Done(720))?.len(), 41);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let (action, entry, r) = request(body)?;
        let (deposit, mut r) = match r.0 {
            [7, 0, 0, 2, rest @ ..] => (true, Reader(rest)),
            [2, rest @ ..] => (false, Reader(rest)),
            _ => return Err(Error::Field),
        };
        let square = Square::read(&mut r)?;
        let bag = ItemId(r.int()?);
        if !deposit && take::<3>(&mut r.0)? != [7, 0, 0] {
            return Err(Error::Field);
        }
        if r.0 != [0] {
            return Err(Error::Field);
        }
        let transfer = Self {
            action,
            item: ItemId(entry),
            bag,
            square,
            deposit,
        };
        transfer.validate()?;
        Ok(transfer)
    }

    /// Checks the shared action, instance and placement constraints.
    ///
    /// # Errors
    ///
    /// Rejects an absent action, nonpositive or equal IDs and invalid coordinates.
    fn validate(self) -> Result<(), Error> {
        if self.action.0 == 0 || self.item.0 <= 0 || self.bag.0 <= 0 || self.item == self.bag {
            return Err(Error::Field);
        }
        self.square.validate()
    }

    /// Appends the kind-2 endpoint to `w` using the containing item's ID.
    ///
    /// # Errors
    ///
    /// Rejects invalid coordinates after writing the endpoint kind.
    fn endpoint(self, w: &mut Writer) -> Result<(), Error> {
        w.0.push(2);
        self.square.write(w)?;
        w.int(self.bag.0);
        Ok(())
    }

    /// Encodes the private server `phase` for `player`. See [Self::decode].
    ///
    /// Retrieval clears the source on completion while retaining the child ID.
    ///
    /// # Errors
    ///
    /// Rejects invalid instances, square, reference or player, a client request
    /// phase and negative durations in milliseconds.
    pub fn reply(self, player: OnlineId, phase: Phase) -> Result<Vec<u8>, Error> {
        self.validate()?;
        reply(self.action, player, self.item.0, phase, |w| {
            if self.deposit {
                inventory(w, player);
                self.endpoint(w)?;
            } else {
                if matches!(phase, Phase::Done(_)) {
                    w.0.push(0);
                } else {
                    self.endpoint(w)?;
                }
                inventory(w, player);
            }
            Ok(())
        })
    }

    /// Encodes the public ground-bag change for the authoritative child `item`.
    ///
    /// A deposit sends one sized record in ID 125. A withdrawal sends only
    /// the item ID in ID 126. Deliver the change to viewers of the bag after
    /// commit, separately from the player's private inventory. See [Self::decode].
    ///
    /// # Errors
    ///
    /// Rejects invalid transfer fields, a mismatched child ID or, for a
    /// deposit, a negative dictionary key or record outside 8 to 4096 bytes.
    pub fn update(self, item: Item<'_>) -> Result<Vec<u8>, Error> {
        self.validate()?;
        if item.id != self.item {
            return Err(Error::Field);
        }
        let size = if self.deposit {
            if item.registry < 0 || item.fields.is_empty() {
                return Err(Error::Field);
            }
            if item.fields.len() > 4089 {
                return Err(Error::Length);
            }
            34 + item.fields.len()
        } else {
            23
        };
        let mut w = Writer(Vec::with_capacity(size));
        w.0.extend([0x86, 0, if self.deposit { 125 } else { 126 }]);
        self.endpoint(&mut w)?;
        w.0.extend(1_i16.to_be_bytes());
        if self.deposit {
            w.int(1);
            equipment::sized_item(&mut w.0, item).map_err(|_| Error::Length)?;
        } else {
            w.int(item.id.0);
        }
        Ok(w.0)
    }
}

/// A primary player requesting one loose item, game ID 120.
///
/// The entry itself carries a sentinel. Only the source world object
/// identifies the instance. See [`Self::decode`] for an example.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pickup {
    /// Transaction reference scoped to the current session.
    pub action: ActionId,
    /// Inventory instance inside the source world object.
    pub item: ItemId,
    /// Tile and floor where the caller must verify the world object.
    pub square: Square,
}

/// Direction-specific framing for a transfer whose source disappears on completion.
impl Pickup {
    /// Decodes one complete client `body` without authorizing the pickup.
    ///
    /// The caller checks generation, distance, availability and destination
    /// capacity before accepting the action.
    ///
    /// # Errors
    ///
    /// Rejects malformed or incomplete envelopes, additional entries,
    /// zero references, invalid identities, out-of-bounds coordinates,
    /// unsupported endpoints, extra options and trailing data.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{ItemId, Phase}, objects::Pickup};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/equipment/pickup.bin"));
    /// let request = Pickup::decode(body)?;
    /// assert_eq!(request.item, ItemId(700));
    /// assert_eq!(request.reply(OnlineId(4), Phase::Accepted(1000))?.len(), 41);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let (action, entry, mut r) = request(body)?;
        // Select the world object itself rather than a child.
        if entry != -1 || take::<1>(&mut r.0)? != [2] {
            return Err(Error::Field);
        }
        let square = Square::read(&mut r)?;
        let item = ItemId(r.int()?);
        if item.0 == -1 || take::<4>(&mut r.0)? != [7, 0, 0, 0] {
            return Err(Error::Field);
        }
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(Self {
            action,
            item,
            square,
        })
    }

    /// Encodes the server `phase` for `player` on reliable ordered channel one.
    ///
    /// Acceptance retains the source. Completion omits it and follows
    /// the square removal and private inventory addition after commit.
    /// See [`Self::decode`] for an example.
    ///
    /// # Errors
    ///
    /// Rejects a request phase, negative milliseconds, a player outside
    /// 0 through 1023, zero reference, missing item or invalid square.
    pub fn reply(self, player: OnlineId, phase: Phase) -> Result<Vec<u8>, Error> {
        if self.item.0 == -1 {
            return Err(Error::Field);
        }
        self.square.validate()?;
        reply(self.action, player, -1, phase, |w| {
            if matches!(phase, Phase::Accepted(_)) {
                w.0.push(2);
                self.square.write(w)?;
                w.int(self.item.0);
            } else {
                w.0.push(0);
            }
            inventory(w, player);
            Ok(())
        })
    }
}
