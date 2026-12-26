//! Direct inventory transfers for the six storage parts of an introduced CarNormal.

use super::{
    ActionId, Error, Item, ItemId, OnlineId, Phase, Square, Writer, equipment, inventory, reply,
    request, take,
};
use crate::objects::VehicleId;

/// One primary player's ID 120 cargo request. See [Self::decode].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VehicleTransfer {
    /// Transaction reference scoped to the current connection.
    pub action: ActionId,
    /// Positive instance ID of one direct child.
    pub item: ItemId,
    /// Tile occupied by the vehicle, independent of the interaction point.
    pub square: Square,
    /// World-local vehicle table index.
    pub vehicle: VehicleId,
    /// CarNormal part index, 1 for the trunk, 2–5 for seats or 6 for the glove box.
    pub part: i16,
    /// True for root to vehicle, false for retrieval into the root inventory.
    pub deposit: bool,
}

/// Appends a vehicle container at `square` for `vehicle` and `part` to `out`.
///
/// # Errors
///
/// Rejects an invalid vehicle index, square or unsupported part. Discard
/// partial output on failure.
fn endpoint(out: &mut Writer, square: Square, vehicle: VehicleId, part: i16) -> Result<(), Error> {
    address(vehicle, part)?;
    out.0.push(6);
    square.write(out)?;
    out.0.extend(vehicle.0.to_be_bytes());
    out.0.extend(part.to_be_bytes());
    Ok(())
}

/// Checks that `vehicle` and `part` are representable cargo indices.
///
/// # Errors
///
/// Rejects reserved or negative indices and parts outside the six compartments.
fn address(vehicle: VehicleId, part: i16) -> Result<(), Error> {
    if !(0..i16::MAX).contains(&vehicle.0) || !(1..=6).contains(&part) {
        return Err(Error::Index);
    }
    Ok(())
}

/// Typed requests, transaction responses and changes to an existing vehicle.
impl VehicleTransfer {
    /// Reads one complete client `body` without resolving the car or item.
    ///
    /// The caller checks authority, the live vehicle square, model, occupancy,
    /// access, transfer sequence, ownership, weight and capacity.
    ///
    /// # Errors
    ///
    /// Rejects unsupported routes, nonprimary actors, bad framing, nonpositive
    /// IDs, invalid part or vehicle indices, options and trailing data.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Item, Phase}, objects::VehicleTransfer};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/vehicles/cargo-trunk.bin"));
    /// let request = VehicleTransfer::decode(body)?;
    /// assert_eq!(request.part, 1);
    /// assert!(request.deposit);
    /// assert_eq!(request.reply(OnlineId(4), Phase::Accepted(100))?.len(), 41);
    /// let item = Item { id: request.item, registry: 17, fields: &[0; 9] };
    /// assert_eq!(request.addition(item)?.len(), 43);
    /// # Ok::<(), protocol::equipment::Error>(())
    /// ```
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let (action, entry, mut r) = request(body)?;
        let deposit = r.0.starts_with(&[7, 0, 0]);
        if deposit {
            take::<3>(&mut r.0)?;
        }
        if take::<1>(&mut r.0)? != [6] || entry <= 0 {
            return Err(Error::Field);
        }
        let square = Square::read(&mut r)?;
        let vehicle = VehicleId(i16::from_be_bytes(take(&mut r.0)?));
        let part = i16::from_be_bytes(take(&mut r.0)?);
        address(vehicle, part)?;
        if !deposit && take::<3>(&mut r.0)? != [7, 0, 0] {
            return Err(Error::Field);
        }
        if r.0 != [0] {
            return Err(Error::Field);
        }
        Ok(Self {
            action,
            item: ItemId(entry),
            square,
            vehicle,
            part,
            deposit,
        })
    }

    /// Builds the private server `phase` for `player`. See [Self::decode].
    ///
    /// Both endpoints remain present on completion. Use
    /// [crate::objects::reject_transfer] for a refusal.
    ///
    /// # Errors
    ///
    /// Rejects a client phase, negative milliseconds, invalid identity,
    /// unsupported part or out-of-range tile.
    pub fn reply(self, player: OnlineId, phase: Phase) -> Result<Vec<u8>, Error> {
        if self.item.0 <= 0 {
            return Err(Error::Field);
        }
        reply(self.action, player, self.item.0, phase, |out| {
            if self.deposit {
                inventory(out, player);
            }
            endpoint(out, self.square, self.vehicle, self.part)?;
            if !self.deposit {
                inventory(out, player);
            }
            Ok(())
        })
    }

    /// Adds the committed `item` to this destination in ID 125. See [Self::decode].
    ///
    /// # Errors
    ///
    /// Rejects withdrawals, zero references, substituted instances and all
    /// invalid additions described by [Self::contents].
    pub fn addition(self, item: Item<'_>) -> Result<Vec<u8>, equipment::Error> {
        if !self.deposit || self.action.0 == 0 || item.id != self.item {
            return Err(equipment::Error::Field);
        }
        Self::contents(self.square, self.vehicle, self.part, &[item])
    }

    /// Adds `items` to a known `part` of `vehicle` at `square` in ID 125.
    ///
    /// The part must already be registered. These groups append new
    /// instances without replacing previous ones. See [Self::decode].
    ///
    /// # Errors
    ///
    /// Rejects an invalid endpoint, empty or excessive lists, invalid or
    /// duplicate IDs, negative registry keys, missing fields, items outside
    /// 8–4096 bytes and messages exceeding 16 KiB.
    pub fn contents(
        square: Square,
        vehicle: VehicleId,
        part: i16,
        items: &[Item<'_>],
    ) -> Result<Vec<u8>, equipment::Error> {
        if items.is_empty() {
            return Err(equipment::Error::Length);
        }
        let mut out = Writer(vec![0x86, 0, 125]);
        endpoint(&mut out, square, vehicle, part)?;
        equipment::cargo_items(&mut out.0, items)?;
        Ok(out.0)
    }

    /// Removes a committed withdrawal from this part in ID 126. See [Self::decode].
    ///
    /// # Errors
    ///
    /// Rejects deposits, zero transaction references, invalid identities,
    /// unsupported parts and out-of-range coordinates.
    pub fn removal(self) -> Result<Vec<u8>, Error> {
        if self.deposit || self.action.0 == 0 || self.item.0 <= 0 {
            return Err(Error::Field);
        }
        let mut out = Writer(Vec::with_capacity(23));
        out.0.extend([0x86, 0, 126]);
        endpoint(&mut out, self.square, self.vehicle, self.part)?;
        out.0.extend(1_i16.to_be_bytes());
        out.int(self.item.0);
        Ok(out.0)
    }
}
