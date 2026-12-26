//! Validate a self-treatment, then project its private post-commit notifications.

/// Atomically consumes the verified rag and updates the injured character.
pub(in crate::udp) use crate::profiles::wound::bandage as save;
/// Reserves the returned item and saves the exposed wound in the same transaction.
pub(in crate::udp) use crate::profiles::wound::save_removal;
use protocol::{
    character::{Clothing, Inventory},
    connected::OnlineId,
    equipment::{Actor, ApplyBandage, Container, Group, Packet},
    login::Error,
    vitals::{Snapshot, State, Xp},
};
use std::{
    hash::{BuildHasher, RandomState},
    time::Duration,
};

/// A pending treatment, private until the SQLite worker commits the complete action.
pub(in crate::udp) struct Treatment {
    /// Validated save with the rag, bleeding and authorized XP updated.
    pub(in crate::udp) after: Inventory,
    /// Authoritative action duration using twenty milliseconds per game unit.
    pub(in crate::udp) duration: Duration,
    /// Ordered channel and game body pairs for the owner, excluding Done.
    pub(in crate::udp) messages: Vec<(u8, Vec<u8>)>,
    /// Unordered private stat update requested by the hemophobia branch.
    pub(in crate::udp) delta: Option<Vec<u8>>,
}

/// Projects the exact script field for `player` from the staged `inventory`.
///
/// The script raises panic, but the mask it actually supplies selects
/// idleness. The complete ID 168 conveys the new panic separately.
///
/// # Errors
///
/// Rejects unsupported saved statistics or an invalid online identity.
fn delta(inventory: &Inventory, player: OnlineId) -> Result<Vec<u8>, Error> {
    Snapshot {
        player,
        state: State::StatsDelta {
            mask: 0x100,
            values: vec![inventory.saved_stats()?[8]],
        },
    }
    .encode()
    .map_err(|_| Error::Field)
}

/// Returns the saved Doctor level and duration shared by both dressing operations.
///
/// # Errors
///
/// Rejects a skill outside the supported range in `xp`.
fn timing(xp: &Xp) -> Result<(u8, Duration), Error> {
    let level = xp
        .levels
        .iter()
        .find_map(|(name, level)| (name == "Doctor").then_some(*level))
        .unwrap_or(0);
    let skill = u8::try_from(level).map_err(|_| Error::Field)?;
    if skill > 10 {
        return Err(Error::Field);
    }
    Ok((
        skill,
        Duration::from_millis((120 - 4 * u64::from(skill)) * 20),
    ))
}

/// Prepares removal of a clean dressing from `part` in the owner's `inventory`.
///
/// The caller supplies the new `rag` instance and online `player`. Return
/// private messages only after the enclosing transaction commits.
///
/// # Errors
///
/// Rejects invalid injuries, incorrect items, full inventories, invalid
/// player records or unrepresentable responses without modifying the owner.
pub(in crate::udp) fn remove(
    inventory: &Inventory,
    player: OnlineId,
    part: u8,
    rag: Clothing,
) -> Result<Treatment, Error> {
    let xp = inventory.experience().map_err(|_| Error::Field)?;
    let (_, duration) = timing(&xp)?;
    let item = rag.id();
    let after = inventory.without_rag(part, rag)?;
    let addition = Packet::Add {
        target: Container::Inventory(Actor::Online(player)),
        groups: vec![Group {
            item: after.get(item).ok_or(Error::Index)?.item(),
            second: None,
        }],
    }
    .encode()
    .map_err(|_| Error::Field)?;
    let damage = after.damage_snapshot(player, super::wound::carry(&after, &xp)?)?;
    let mut messages = vec![(1, addition), (10, damage)];
    let delta = if xp.traits.iter().any(|name| name == "base:hemophobic") {
        messages.push((12, after.treatment_stats(player)?));
        Some(delta(&after, player)?)
    } else {
        None
    };
    Ok(Treatment {
        after,
        duration,
        messages,
        delta,
    })
}

/// Prepares `request` from the saved `inventory` of `player` without changing live state.
///
/// The actor, patient and limb owner were checked by [ApplyBandage::decode].
/// A single draw determines the proposed rag lifetime. Storage independently
/// validates its range without drawing again.
///
/// # Errors
///
/// Rejects unsupported body state, wrong ownership, equipped items,
/// malformed skill records or an invalid private response.
pub(in crate::udp) fn prepare(
    inventory: &Inventory,
    player: OnlineId,
    request: ApplyBandage,
) -> Result<Treatment, Error> {
    let xp = inventory.experience().map_err(|_| Error::Field)?;
    let (skill, duration) = timing(&xp)?;
    let [a, b, ..] = RandomState::new().hash_one(request.item).to_le_bytes();
    let draw = f32::from(u16::from_le_bytes([a, b])) / 65536.0;
    let life = 2.0 + (f32::from(skill) + 1.0) * 0.5 * (1.0 + draw);
    let after = inventory.with_rag(request, life)?;
    let updated = after.experience().map_err(|_| Error::Field)?;
    let panic = xp.traits.iter().any(|name| name == "base:hemophobic");
    let removal = Packet::Remove {
        target: Container::Inventory(Actor::Online(player)),
        item: request.item,
    }
    .encode()
    .map_err(|_| Error::Field)?;
    let damage = after.damage_snapshot(player, super::wound::carry(&after, &updated)?)?;
    let experience = Snapshot {
        player,
        state: State::Xp(updated),
    }
    .encode()
    .map_err(|_| Error::Field)?;
    let mut messages = vec![(1, removal), (10, damage), (11, experience)];
    let delta = if panic {
        messages.push((12, after.treatment_stats(player)?));
        Some(delta(&after, player)?)
    } else {
        None
    };
    Ok(Treatment {
        after,
        duration,
        messages,
        delta,
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/udp/join/bandage.rs"]
mod tests;
