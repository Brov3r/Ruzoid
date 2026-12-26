//! Strict self-treatment action references from ID 122.

use super::*;

/// One primary player applying a dressing to their own body. See [Self::decode].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ApplyBandage {
    /// Nonzero reference in the timed-action family.
    pub action: ActionId,
    /// Instance in the authenticated primary player's inventory.
    pub item: ItemId,
    /// Anatomical index from zero to sixteen inclusive.
    pub part: u8,
}

/// Resolves only packet identity. The simulation owns treatment eligibility.
impl ApplyBandage {
    /// Checks the complete game `body` against authenticated `player`.
    ///
    /// # Errors
    ///
    /// Rejects missing or extra data, another patient, foreign body
    /// references, dressing removal and non-primary slots.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{ApplyBandage,Error}};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/equipment/apply-bandage.bin"));
    /// assert_eq!(ApplyBandage::decode(body,OnlineId(0))?.part,3);
    /// # Ok::<(), Error>(())
    /// ```
    pub fn decode(body: &[u8], player: OnlineId) -> Result<Self, Error> {
        match Dressing::decode(body, player)? {
            Dressing::Apply(request) => Ok(request),
            Dressing::Remove { .. } => Err(Error::Field),
        }
    }
}

/// A checked dressing request for the local survivor. See [Self::decode].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dressing {
    /// Apply a specific inventory item.
    Apply(
        /// Checked root instance and anatomy.
        ApplyBandage,
    ),
    /// Remove an existing dressing without specifying an inventory item.
    Remove {
        /// Session-local timed action reference.
        action: ActionId,
        /// Checked anatomical index in the range 0 through 16.
        part: u8,
    },
}

/// Resolves the patient and limb before the server selects any item to return.
impl Dressing {
    /// Reads the complete `body` for the authenticated `player`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent flags, invalid anatomy, foreign identities,
    /// unsupported items, invalid lengths and unrelated actions.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Dressing, Error}};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/equipment/remove-bandage.bin"));
    /// assert!(matches!(Dressing::decode(body, OnlineId(0))?,
    ///     Dressing::Remove { part: 3, .. }));
    /// # Ok::<(), Error>(())
    /// ```
    pub fn decode(body: &[u8], player: OnlineId) -> Result<Self, Error> {
        let Packet::TimedRequest {
            action,
            kind: "ISApplyBandage",
            arguments,
            ..
        } = Packet::decode(body, Source::Client)?
        else {
            return Err(Error::Message);
        };
        let mut r = Reader(arguments);
        check(r.int()? == 5)?;
        let owned = |r: &mut Reader<'_>| check(short(r)? == player.0 && byte(r)? == 0);
        for key in ["character", "otherPlayer"] {
            argument(&mut r, key, 8)?;
            owned(&mut r)?;
        }
        check(byte(&mut r)? == 1 && r.text()? == "item")?;
        let item = match byte(&mut r)? {
            6 => {
                check(container(&mut r, Source::Client)? == Container::Inventory(Actor::Primary))?;
                let id = item_id(&mut r)?;
                check(id.0 > 0)?;
                Some(id)
            }
            27 => None,
            _ => return Err(Error::Field),
        };
        argument(&mut r, "bodyPart", 10)?;
        owned(&mut r)?;
        let part = u8::try_from(r.int()?).map_err(|_| Error::Field)?;
        argument(&mut r, "doIt", 5)?;
        check(part < 17 && flag(&mut r)? == item.is_some() && r.0.is_empty())?;
        Ok(match item {
            Some(item) => Self::Apply(ApplyBandage { action, item, part }),
            None => Self::Remove { action, part },
        })
    }
}
