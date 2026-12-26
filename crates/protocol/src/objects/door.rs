//! Ordinary door reports and authoritative transitions in SyncIsoObject, game ID 197.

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
        let Object { square, index } = object;
        square.validate()?;
        if !(1..=127).contains(&index) || player.is_some_and(|id| !(0..=1023).contains(&id.0)) {
            return Err(Error::Field);
        }
        let mut body = Vec::with_capacity(31);
        body.extend([0x86, 0, 197]);
        body.extend(square.x.to_be_bytes());
        body.extend(square.y.to_be_bytes());
        body.extend(i32::from(square.z).to_be_bytes());
        body.extend([u8::try_from(index).map_err(|_| Error::Index)?, 1, 0, 17]);
        body.extend([u8::from(open), 0, 0, 0, 0]);
        body.extend(500_i32.to_be_bytes());
        body.extend(player.map_or(-1, |id| id.0).to_be_bytes());
        body.push(0);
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
        if health < 0 || take(&mut r.0)? != [0] {
            return Err(Error::Field);
        }
        if !r.0.is_empty() {
            return Err(Error::Length);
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
