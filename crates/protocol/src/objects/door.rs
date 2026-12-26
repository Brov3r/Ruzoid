//! Ordinary and multipart door reports and authoritative transitions in SyncIsoObject, game ID 197.

use super::{Error, Object, OnlineId, Reader, Square, take};

/// One untrusted snapshot of a door. See [`DoorReport::decode`].
///
/// The client can report an unlock and a separate opening during a single
/// interaction. Neither the order nor the reported player proves authority.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DoorReport {
    /// Square and object index claimed by the sender.
    pub object: Object,
    /// Whether the door is currently open.
    pub open: bool,
    /// Whether the door is locked.
    pub locked: bool,
    /// Whether the lock requires a key.
    pub key_locked: bool,
    /// Whether the player tried to toggle a locked door.
    pub tried_locked: bool,
    /// Whether the player tried to toggle a barricaded door.
    pub tried_barricaded: bool,
    /// Remaining health in points, without a verified maximum for this sprite.
    pub health: i32,
    /// Last player known to the sender, absent for the wire sentinel −1.
    pub player: Option<OnlineId>,
}

/// Allocation-free validation for one complete non-garage report.
impl DoorReport {
    /// Builds the observer update for a full-health unlocked ordinary door.
    ///
    /// Supply the verified ground-floor `object`, committed `open` flag and
    /// server-issued `player`. No client report fields are copied implicitly.
    ///
    /// # Errors
    ///
    /// Rejects invalid coordinates, unsupported indices or out-of-range players.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, objects::{DoorReport, Object, Square}};
    /// let object = Object { square: Square { x: 10768, y: 10267, z: 0 }, index: 3 };
    /// let update = DoorReport::unlocked(object, true, OnlineId(4))?;
    /// assert_eq!(update.len(), 31);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn unlocked(object: Object, open: bool, player: OnlineId) -> Result<Vec<u8>, Error> {
        let Object { square, index } = object;
        square.validate()?;
        if square.z != 0 || !matches!(index, 2 | 3) || !(0..=1023).contains(&player.0) {
            return Err(Error::Field);
        }
        Self::map_state(object, open, Some(player))
    }

    /// Encodes an unlocked full-health door at the confirmed indexed `object`.
    ///
    /// An `open` door selects its open sprite. Pass the current `player`
    /// for a live transition and `None` for an actor-free state replay.
    ///
    /// # Errors
    ///
    /// Rejects invalid floor, tile, object ordinal or active player identity.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::objects::{DoorReport, Object, Square};
    /// let object = Object { square: Square { x: 20, y: 30, z: 1 }, index: 3 };
    /// let bytes = DoorReport::map_state(object, true, None)?;
    /// assert_eq!(DoorReport::decode(&bytes)?.player, None);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn map_state(
        object: Object,
        open: bool,
        player: Option<OnlineId>,
    ) -> Result<Vec<u8>, Error> {
        if object.index == 0 {
            return Err(Error::Field);
        }
        Self::header(object, open, player, false, 500)
    }

    /// Encodes an unlocked indexed leaf or stationary double-door end.
    ///
    /// The caller verifies `object` and full `health` against the map and
    /// selects `open` and the current `player` or `None` for replay.
    ///
    /// # Errors
    ///
    /// Rejects unsupported health, coordinates, ordinal or actor.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::objects::{DoorReport, Object, Square};
    /// let gate = Object { square: Square { x: 90, y: 30, z: 0 }, index: 1 };
    /// let bytes = DoorReport::leaf_state(gate, true, 100, None)?;
    /// assert_eq!(DoorReport::decode(&bytes)?.health, 100);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn leaf_state(
        object: Object,
        open: bool,
        health: i32,
        player: Option<OnlineId>,
    ) -> Result<Vec<u8>, Error> {
        if !matches!(health, 100 | 500) {
            return Err(Error::Field);
        }
        Self::header(object, open, player, false, health)
    }

    /// Writes a full-health, unlocked `object` with the requested `open` state.
    ///
    /// The optional `player` identifies a live actor. The `parts` flag indicates
    /// that the caller will supply a garage suffix. The `health` value comes from the verified material.
    ///
    /// # Errors
    ///
    /// Rejects invalid square, index or actor values.
    fn header(
        object: Object,
        open: bool,
        player: Option<OnlineId>,
        parts: bool,
        health: i32,
    ) -> Result<Vec<u8>, Error> {
        let Object { square, index } = object;
        square.validate()?;
        if !(0..=127).contains(&index) || player.is_some_and(|id| !(0..=1023).contains(&id.0)) {
            return Err(Error::Field);
        }
        let mut body = Vec::with_capacity(31);
        body.extend([0x86, 0, 197]);
        body.extend(square.x.to_be_bytes());
        body.extend(square.y.to_be_bytes());
        body.extend(i32::from(square.z).to_be_bytes());
        body.extend([u8::try_from(index).map_err(|_| Error::Index)?, 1, 0, 17]);
        body.extend([u8::from(open), 0, 0, 0, 0]);
        body.extend(health.to_be_bytes());
        body.extend(player.map_or(-1, |id| id.0).to_be_bytes());
        body.push(u8::from(parts));
        Ok(body)
    }

    /// Returns the ordinary door fields of a complete client `body`.
    ///
    /// # Errors
    ///
    /// Rejects different envelopes, invalid squares or indices, unsupported
    /// object states and classes, non-boolean flags, negative health, invalid
    /// player IDs, garage parts, truncation and trailing bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::objects::DoorReport;
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/services/197-solo-375-open.bin"));
    /// let report = DoorReport::decode(body)?;
    /// assert!(report.open && !report.locked);
    /// assert_eq!(report.object.index, 3);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut r = Reader(body.strip_prefix(&[0x86, 0, 197]).ok_or(Error::Message)?);
        let report = Self::read(&mut r, false)?;
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(report)
    }

    /// Reads class 17 from `r` and verifies the expected `parts` discriminator.
    ///
    /// # Errors
    ///
    /// Returns an error on truncation or any invalid common field.
    fn read(r: &mut Reader<'_>, parts: bool) -> Result<Self, Error> {
        let square = Square {
            x: r.int()?,
            y: r.int()?,
            z: i8::try_from(r.int()?).map_err(|_| Error::Field)?,
        };
        square.validate()?;
        let [index @ 0..=127, 1, 0, 17] = take(&mut r.0)? else {
            return Err(Error::Field);
        };
        let flags = take::<5>(&mut r.0)?;
        if flags.iter().any(|flag| *flag > 1) {
            return Err(Error::Field);
        }
        let [open, locked, key_locked, tried_locked, tried_barricaded] = flags.map(|v| v == 1);
        let health = r.int()?;
        let player = match i16::from_be_bytes(take(&mut r.0)?) {
            -1 => None,
            id @ 0..=1023 => Some(OnlineId(id)),
            _ => return Err(Error::Index),
        };
        if health < 0 || take(&mut r.0)? != [u8::from(parts)] {
            return Err(Error::Field);
        }
        Ok(Self {
            object: Object {
                square,
                index: i16::from(index),
            },
            open,
            locked,
            key_locked,
            tried_locked,
            tried_barricaded,
            health,
            player,
        })
    }
}

/// A bounded multipart claim. See [GarageReport::decode].
///
/// The caller must compare the exact part order with trusted map geometry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GarageReport {
    /// Report about the selected member of the group.
    pub door: DoorReport,
    /// Selected member, predecessors and successors in wire order.
    pub parts: Vec<Object>,
}

/// Decodes and writes the garage extension of ID 197.
impl GarageReport {
    /// Checks the selected `root`, axis, spacing and order of `parts`.
    ///
    /// # Errors
    ///
    /// Rejects out-of-range addresses, a missing root, gaps, duplicate
    /// sections or interleaved walks along the two sides.
    fn check(root: Object, parts: &[Object]) -> Result<(), Error> {
        let [first, second, ..] = parts else {
            return Err(Error::Length);
        };
        if *first != root || parts.len() > 127 {
            return Err(Error::Field);
        }
        let north = second.square.y == root.square.y;
        let mut previous = 0;
        let mut next = 0;
        for member in parts.iter().skip(1) {
            let square = member.square;
            square.validate()?;
            if !(0..=127).contains(&member.index) || square.z != root.square.z {
                return Err(Error::Field);
            }
            let dx = square.x - root.square.x;
            let dy = square.y - root.square.y;
            let (along, across) = if north { (dx, dy) } else { (-dy, dx) };
            if across != 0 {
                return Err(Error::Field);
            }
            if next == 0 && along == previous - 1 {
                previous = along;
            } else if along == next + 1 {
                next = along;
            } else {
                return Err(Error::Field);
            }
        }
        Ok(())
    }

    /// Reads a complete class 17 `body` with a garage part list.
    ///
    /// Checks the signed count against the exact remaining length before
    /// allocating. Each record must identify a stationary square object.
    ///
    /// # Errors
    ///
    /// Rejects malformed headers, counts, addresses, order or trailing bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::objects::GarageReport;
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/services/197-garage-open.bin"));
    /// let report = GarageReport::decode(body)?;
    /// assert_eq!(report.parts.len(), 4);
    /// assert!(report.door.open);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut r = Reader(body.strip_prefix(&[0x86, 0, 197]).ok_or(Error::Message)?);
        let door = DoorReport::read(&mut r, true)?;
        let [count @ 2..=127] = take(&mut r.0)? else {
            return Err(Error::Length);
        };
        if r.0.len() != usize::from(count) * 12 {
            return Err(Error::Length);
        }
        let mut parts = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let [1, high, low] = take(&mut r.0)? else {
                return Err(Error::Field);
            };
            parts.push(Object {
                index: i16::from_be_bytes([high, low]),
                square: Square::read(&mut r)?,
            });
        }
        Self::check(door.object, &parts)?;
        Ok(Self { door, parts })
    }

    /// Encodes the unlocked `open` state of trusted ordered `parts`.
    ///
    /// Supply `player` for a live update or `None` for replay.
    ///
    /// # Errors
    ///
    /// Rejects invalid members, order, count or player identity.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::objects::GarageReport;
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/services/197-garage-closed.bin"));
    /// let report = GarageReport::decode(body)?;
    /// let replay = GarageReport::state(&report.parts, false, None)?;
    /// assert_eq!(GarageReport::decode(&replay)?.door.player, None);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn state(parts: &[Object], open: bool, player: Option<OnlineId>) -> Result<Vec<u8>, Error> {
        let root = *parts.first().ok_or(Error::Length)?;
        let mut w = super::Writer(DoorReport::header(root, open, player, true, 500)?);
        Self::check(root, parts)?;
        w.0.reserve(1 + 12 * parts.len());
        w.0.push(u8::try_from(parts.len()).map_err(|_| Error::Length)?);
        for part in parts {
            w.0.push(1);
            w.0.extend(part.index.to_be_bytes());
            part.square.write(&mut w)?;
        }
        Ok(w.0)
    }
}
