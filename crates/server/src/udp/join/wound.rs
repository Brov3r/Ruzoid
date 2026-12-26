//! Owner-only injury projections for window strikes and loose glass.

/// Applies the body change in the pane's existing SQLite transaction.
pub(in crate::udp) use crate::profiles::wound::save;
use protocol::{character::Inventory, connected::OnlineId, login::Error, vitals::Xp};
use std::hash::{BuildHasher, RandomState};

/// Projects the current carry limit from `xp` and the saved `inventory`.
///
/// The supported profile has no hunger, sickness or thirst penalties.
/// The integer scale factors preserve truncation at both calculation steps.
///
/// # Errors
///
/// Rejects a missing or invalid Strength level.
pub(in crate::udp) fn carry(inventory: &Inventory, xp: &Xp) -> Result<i32, Error> {
    let strength = xp
        .levels
        .iter()
        .find_map(|(name, level)| (name == "Strength").then_some(*level))
        .and_then(|level| usize::try_from(level).ok())
        .ok_or(Error::Field)?;
    let base = *[6, 7, 8, 9, 11, 12, 14, 15, 16, 18, 20]
        .get(strength)
        .ok_or(Error::Field)?;
    let bleeding = inventory
        .body_parts()
        .iter()
        .filter(|part| part.conditions[0])
        .count();
    let loss = 100.0 - super::overall_health(inventory.health());
    let penalty = i32::from(bleeding >= 2)
        + i32::from(loss > 40.0)
        + i32::from(loss > 60.0)
        + i32::from(loss > 75.0);
    let factor = xp
        .traits
        .iter()
        .find_map(|name| match name.as_str() {
            "base:strong" => Some(150),
            "base:weak" => Some(75),
            "base:feeble" => Some(90),
            "base:stout" => Some(125),
            _ => None,
        })
        .unwrap_or(100);
    Ok((base - penalty).max(0) * factor / 100)
}

/// Draws duration, bleeding and shard samples in `[0, 1)` from `random` for `player`.
fn timers(random: &RandomState, player: OnlineId) -> [f32; 3] {
    [0u8, 1, 2].map(|slot| {
        let [a, b, ..] = random.hash_one((player, slot)).to_le_bytes();
        f32::from(u16::from_le_bytes([a, b])) / 65536.0
    })
}

/// Stages one wound in `inventory` and returns the new inventory and private
/// ID 167 for `player`. Submit both inventories to [save] before publication.
///
/// # Errors
///
/// Rejects unsupported held items, exhausted healthy limbs, invalid players or
/// unsupported profiles. No persistent or live state changes here.
pub(in crate::udp) fn window(
    inventory: &Inventory,
    player: OnlineId,
) -> Result<(Inventory, Vec<u8>), Error> {
    let random = RandomState::new();
    let choice = random.hash_one(player);
    let mut limbs = inventory
        .body_parts()
        .iter()
        .take(4)
        .enumerate()
        .filter_map(|(i, part)| part.unwounded().then_some(i));
    let count = u64::try_from(limbs.clone().count()).map_err(|_| Error::Length)?;
    let rank = choice.checked_rem(count).ok_or(Error::Field)?;
    let index = limbs
        .nth(usize::try_from(rank).map_err(|_| Error::Index)?)
        .ok_or(Error::Index)?;
    strike(
        inventory,
        player,
        index,
        random.hash_one((player, 3u8)).is_multiple_of(7),
        timers(&random, player),
    )
}

/// The one shard proposal generated for a validated contact with loose glass.
pub(in crate::udp) struct FootInjury {
    /// Left or right foot index chosen once at admission.
    pub(in crate::udp) foot: u8,
    /// Character to persist with the selected shard timers.
    pub(in crate::udp) after: Inventory,
    /// Private ID 167 for release after commit.
    pub(in crate::udp) damage: Vec<u8>,
}

/// Draws either foot once and stages the private report for `player`.
///
/// Returns the foot index, changed `inventory` and owner damage envelope,
/// or no proposal if that foot is already injured. Never redraw the foot.
///
/// # Errors
///
/// Rejects footwear, invalid skills, unsupported timers or an invalid owner.
pub(in crate::udp) fn step(
    inventory: &Inventory,
    player: OnlineId,
) -> Result<Option<FootInjury>, Error> {
    let random = RandomState::new();
    let foot = 15 + (random.hash_one(player).to_le_bytes()[0] & 1);
    let index = usize::from(foot);
    if !inventory
        .body_parts()
        .get(index)
        .is_some_and(|part| part.unwounded())
    {
        return Ok(None);
    }
    let (after, damage) = strike(inventory, player, index, true, timers(&random, player))?;
    Ok(Some(FootInjury {
        foot,
        after,
        damage,
    }))
}

/// Applies either the `shard` or scratch branch to healthy `index`.
///
/// `draws` supplies independent uniform samples in the half-open unit
/// interval for duration, bleeding and glass. Returns the staged
/// `inventory` and a private report for `player`.
///
/// # Errors
///
/// Rejects invalid saved skills, unsupported injury combinations or a
/// malformed owner identity.
fn strike(
    inventory: &Inventory,
    player: OnlineId,
    index: usize,
    shard: bool,
    draws: [f32; 3],
) -> Result<(Inventory, Vec<u8>), Error> {
    let xp = inventory.experience().map_err(|_| Error::Field)?;
    let max_weight = carry(inventory, &xp)?;
    let fast = xp.traits.iter().any(|name| name == "base:fasthealer");
    let slow = xp.traits.iter().any(|name| name == "base:slowhealer");
    let (low, high) = match (shard, fast, slow) {
        (false, true, _) => (5.0, 10.0),
        (false, _, true) => (20.0, 30.0),
        (false, _, _) => (12.0, 20.0),
        (true, true, _) => (11.0, 15.0),
        (true, _, true) => (20.0, 32.0),
        (true, _, _) => (15.0, 20.0),
    };
    let [duration, bleed, glass] = draws;
    let time = low + (high - low) * duration;
    let bleeding = if shard {
        time * (0.7 + 0.3 * bleed) + 5.0 + 5.0 * glass
    } else {
        time * (0.3 + 0.3 * bleed)
    } * if matches!(index, 2 | 3) { 0.3 } else { 0.2 };
    let next = if shard && matches!(index, 15 | 16) {
        inventory.with_foot_wound(index, time, bleeding)?
    } else {
        inventory.with_window_wound(index, shard, time, bleeding)?
    };
    let report = next.damage_snapshot(player, max_weight)?;
    Ok((next, report))
}

#[cfg(test)]
#[path = "../../../tests/unit/udp/join/wound.rs"]
mod tests;
