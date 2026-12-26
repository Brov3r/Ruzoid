//! Private survivor snapshots released once after the local introduction.

use net::SessionError;
use protocol::{
    character::Inventory,
    connected::OnlineId,
    raknet::Channel,
    vitals::{Snapshot, State, Xp},
};

/// Returns overall health from the 17 verified `parts` in anatomy order.
///
/// The supported primary profile has no pill damage. A nonpositive result
/// cannot resume a living character.
pub(in crate::udp) fn overall_health(parts: [f32; 17]) -> f32 {
    let modifiers = [
        0.1, 0.1, 0.2, 0.2, 0.3, 0.3, 0.35, 0.4, 0.6, 0.7, 0.4, 0.3, 0.3, 0.2, 0.2, 0.2, 0.2,
    ];
    let damage: f32 = parts
        .into_iter()
        .zip(modifiers)
        .map(|(value, weight)| (100.0 - value) * weight)
        .sum();
    (100.0 - damage).max(0.0)
}

/// A pending private projection of one verified character.
pub(super) struct Status {
    /// Validated inventory sharing immutable save records until the local ACK.
    inventory: Inventory,
    /// Full saved XP record, including all automatically granted traits.
    xp: Xp,
}

/// Builds the owner's first snapshots without retaining a mutable player.
impl Status {
    /// Extracts the verified profile from `inventory` before publication.
    ///
    /// # Errors
    ///
    /// Rejects unsupported experience data before the player can join.
    pub(super) fn read(inventory: &Inventory) -> Result<Self, SessionError> {
        Ok(Self {
            inventory: inventory.clone(),
            xp: inventory.experience().map_err(|error| {
                tracing::debug!(%error, "invalid owner experience");
                SessionError::Mismatch
            })?,
        })
    }

    /// Consumes this projection and addresses four ordered messages to `player`.
    ///
    /// Each pair gives the channel and a complete game envelope.
    ///
    /// # Errors
    ///
    /// Rejects invalid online identities or unsupported snapshot fields.
    pub(super) fn messages(
        self,
        player: OnlineId,
    ) -> Result<[(Channel, Vec<u8>); 4], SessionError> {
        let message = |channel, state| -> Result<_, SessionError> {
            let body = Snapshot { player, state }
                .encode()
                .map_err(|_| SessionError::Mismatch)?;
            Ok((Channel(channel), body))
        };
        let body = super::wound::carry(&self.inventory, &self.xp)
            .and_then(|limit| self.inventory.damage_snapshot(player, limit))
            .map_err(|error| {
                tracing::debug!(%error, "invalid owner body on entry");
                SessionError::Mismatch
            })?;
        let effects = self.inventory.entry_effects().map_err(|error| {
            tracing::debug!(%error, "invalid owner medication history on entry");
            SessionError::Mismatch
        })?;
        Ok([
            (Channel(10), body),
            message(14, State::Health(self.inventory.health()))?,
            message(11, State::Xp(self.xp))?,
            message(13, effects)?,
        ])
    }
}
