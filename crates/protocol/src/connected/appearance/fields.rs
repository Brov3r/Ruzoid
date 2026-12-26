//! Owner-only ID 149 projections for pristine, dictionary-backed supplies.

use super::{Actor, Definitions, Error, Inventory, OnlineId, Packet, rotation};
use crate::equipment::{PLAIN_FIELDS, Source};

/// Builds the shortest field block from full `condition` and script `weight` in thousandths.
///
/// Unused type-specific fields follow a fresh SyncItemFields packet.
fn pristine(condition: u16, weight: u16) -> [u8; PLAIN_FIELDS] {
    let mut fields = [0; PLAIN_FIELDS];
    fields[..4].copy_from_slice(&i32::from(condition).to_be_bytes());
    fields[8..12].copy_from_slice(&(-1_i32).to_be_bytes()); // Remote control ID.
    fields[12..16].copy_from_slice(&1_i32.to_be_bytes()); // Uses.
    fields[38] = 255; // Alpha in a fresh packed ABGR color.
    fields[50..54].copy_from_slice(&(f32::from(weight) / 1000.0).to_be_bytes());
    fields[60..64].copy_from_slice(&(-1_i32).to_be_bytes()); // Unattached.
    fields
}

/// Reconciles existing supplies without accepting changes to the saved character.
impl Inventory {
    /// Compares the local player's ID 149 `body` against this root inventory.
    ///
    /// Returns a private server ID 149 for `owner` on a discrepancy, or
    /// absence when all applicable fields agree. Only the server's trusted
    /// `definitions` can establish maximum condition and weight. The caller
    /// must hold the current confirmed generation outside any pending write.
    /// See [`Inventory`] for character loading and server projection examples.
    ///
    /// # Errors
    ///
    /// Rejects malformed or extended messages, foreign references, unknown
    /// instances, unsupported saves, mismatched definitions and encoding errors.
    pub fn reconcile_plain_fields(
        &self,
        owner: OnlineId,
        definitions: &Definitions,
        body: &[u8],
    ) -> Result<Option<Vec<u8>>, Error> {
        let Packet::ItemFields {
            actor: Actor::Primary,
            item,
            fields,
        } = Packet::decode(body, Source::Client).map_err(|_| Error::Field)?
        else {
            return Err(Error::Message);
        };
        let record = &self.get(item).ok_or(Error::Index)?.record;
        let (key, weight, condition) = definitions
            .plain
            .record(record.registry)
            .ok_or(Error::Field)?;
        if fields.len() != PLAIN_FIELDS
            || !rotation::supply(&record.fields)
            || record.weight != weight
            || record.kind.strip_prefix("Base.") != Some(key)
        {
            return Err(Error::Field);
        }
        let expected = pristine(condition, weight);
        // A reused packet can carry values from other item classes. Compare only
        // fields the client applies to a plain item with no head condition.
        if [0..4, 8..24, 50..54, 60..64, 70..71]
            .into_iter()
            .all(|range| fields.get(range.clone()) == expected.get(range))
        {
            return Ok(None);
        }
        Packet::ItemFields {
            actor: Actor::Online(owner),
            item,
            fields: &expected,
        }
        .encode()
        .map(Some)
        .map_err(|_| Error::Field)
    }
}
