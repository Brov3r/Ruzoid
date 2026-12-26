//! Owner movement modifiers for verified, unobstructed indoor floor types.

use super::{Body, Error, Inventory, OnlineId, Snapshot, State};
use protocol::vitals::{Part, Xp};

/// Tests `position` against room membership and the indexed floor family.
///
/// This selects an injury modifier. It does not authorize movement.
pub(super) fn indoor(position: [f32; 3]) -> bool {
    world::geometry::indoor_floor(position)
}

/// Returns the penalty of a healthy or shard-injured `foot`, excluding other injuries.
fn penalty(foot: &Part) -> Option<f32> {
    if foot.unwounded() {
        return Some(0.0);
    }
    if !foot.stitches[0] {
        return None;
    }
    let timer = foot.symptoms[6] / 15.0;
    Some(if foot.bandage.is_some() {
        (0.7 + timer) * 0.5
    } else {
        1.0 + timer
    })
}

/// Cached owner rates for the two supported footwear states.
pub(super) struct Rates {
    /// Carry capacity in whole units, including bleeding and trait modifiers.
    limit: i32,
    /// Ordered channel and owner packet when wearing shoes.
    shoes: (u8, Body),
    /// Ordered channel and owner packet without shoes.
    bare: (u8, Body),
}

/// Applies the non-running branch of the player's movement calculation.
impl Rates {
    /// Prepares both projections for `owner` from immutable survivor data.
    ///
    /// `inventory` supplies health and stats, `xp` supplies Sprinting and
    /// traits. The current load is compared with `limit` at delivery.
    /// Returns absence outside the verified health and thermal subset.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent stats, levels or an unencodable player report.
    pub(super) fn read(
        owner: OnlineId,
        inventory: &Inventory,
        xp: &Xp,
        limit: i32,
    ) -> Result<Option<Self>, Error> {
        let stats = inventory.saved_stats()?;
        let parts = inventory.body_parts();
        if stats[3] != 1.0 || stats[18] != 37.0 || !parts[6..15].iter().all(Part::unwounded) {
            return Ok(None);
        }
        let (Some(left), Some(right)) = (penalty(&parts[15]), penalty(&parts[16])) else {
            return Ok(None);
        };
        // Alternation starts at the groin, so the right foot has the negative sign.
        let injury = if right > left {
            -(left + right)
        } else {
            left + right
        };
        let mut base = 0.8;
        if xp.traits.iter().any(|name| name == "base:adrenalinejunkie") {
            if stats[13] > 80.0 {
                base += 0.25;
            } else if stats[13] > 65.0 {
                base += 0.2;
            }
        }
        let sprint = xp
            .levels
            .iter()
            .find_map(|(name, level)| (name == "Sprinting").then_some(*level))
            .unwrap_or(0);
        let bonus = f32::from(u8::try_from(sprint).map_err(|_| Error::Field)?) / 20.0;
        let packet = |factor: f32| -> Result<_, Error> {
            let speed = base * (1.0 - (1.0 - factor).abs() * 0.5);
            let walk = if injury.abs() > 0.1 {
                speed
            } else {
                speed * factor
            };
            let run = (speed - 0.15) * factor + bonus - (injury / 1.5).abs();
            let state = State::Injuries([0.01, 1.0, injury, walk.min(1.0), run.min(1.0)]);
            let body = Snapshot {
                player: owner,
                state,
            }
            .encode()
            .map_err(|_| Error::Field)?;
            Ok((9, Body::from(body)))
        };
        Ok(Some(Self {
            limit,
            shoes: packet(1.0)?,
            bare: packet(0.85)?,
        }))
    }

    /// Selects the current footwear projection for `inventory` at `position`.
    ///
    /// Returns absence outside the measured floor or load subset. Item
    /// changes can share a survivor revision, so neither value is cached.
    pub(super) fn current(&self, inventory: &Inventory, position: [f32; 3]) -> Option<&(u8, Body)> {
        if !indoor(position) || !inventory.below_carry_limit(self.limit) {
            return None;
        }
        Some(if inventory.exposed_feet() {
            &self.bare
        } else {
            &self.shoes
        })
    }
}
