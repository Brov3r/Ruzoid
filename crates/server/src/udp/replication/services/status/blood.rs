//! Transient ID 94 floor marks for committed, exposed glass injuries.

use super::{Body, Hub, Inventory, Mode, movement};
use protocol::objects::Response;
use std::hash::{BuildHasher, RandomState};

/// Returns a random integer below the positive exclusive `limit`.
pub(super) fn draw(limit: u16) -> u16 {
    let [a, b, ..] = RandomState::new().hash_one(limit).to_le_bytes();
    u16::from_le_bytes([a, b]) % limit
}

/// Returns the bleeding score for exposed wounds in `inventory`.
///
/// The saved-part reader admits bleeding only for glass injuries. The
/// threshold here avoids inferring aggregate health for mild wounds.
fn score(inventory: &Inventory) -> Option<u16> {
    let mut level = 0;
    for part in inventory.body_parts() {
        let [cut, bite, scratch] = part.injuries;
        if cut || bite || part.health <= 0.0 {
            return None;
        }
        if part.conditions[0] && part.bandage.is_none() && part.symptoms[3] > 0.0 {
            level += 2 + u16::from(scratch);
        }
    }
    (level > 3).then_some(level)
}

/// Samples the two living-player gates for a validated `level` of 4–51.
///
/// Each call to `next` draws below its positive exclusive bound. Return
/// only the first selected type to limit effects on a single status pass.
fn stain(level: u16, next: &mut impl FnMut(u16) -> u16) -> Option<i32> {
    // Sample one 50 ms frame at unit bias. The multiplier is 2.4 (12/5).
    let bound = 1000 / (12 * level);
    let chance = (1.0 / f32::from(level)) * 200.0 * (1.0 / 2.4);
    let attempts = [f32::from(next(bound)) < 0.3 * chance, next(bound) == 0];
    for attempt in attempts {
        if attempt {
            if next(14) == 0 {
                return Some(i32::from(next(8)));
            }
            if next(50) == 0 {
                return Some(i32::from(next(20)));
            }
        }
    }
    None
}

/// Projects the existing body state without routing a second damage action.
impl Hub {
    /// Samples at most one floor mark per eligible player using `next`.
    ///
    /// Only confirmed positions on checked floors are visible. A closed
    /// generation or pending inventory transition cannot create a mark.
    pub(super) fn floor_blood(&self, mut next: impl FnMut(u16) -> u16) {
        for (&session, actor) in &self.members {
            let position = actor.position;
            if position[2] != 0.0
                || !movement::indoor(position)
                || actor.running
                || actor.mailbox.aimed
                || actor.changes.as_ref().is_none_or(|tx| tx.is_closed())
                || self.riding(session)
                || self.items.has_pending(session)
                || self.windows.timed(session)
            {
                continue;
            }
            let Some((_, inventory)) = &actor.inventory else {
                continue;
            };
            let Some(kind) = score(inventory).and_then(|level| stain(level, &mut next)) else {
                continue;
            };
            let effect = Response::Stain {
                position,
                kind,
                square: position.map(f32::floor),
            };
            let body: Body = match effect.encode() {
                Ok(bytes) => bytes.into(),
                Err(error) => {
                    tracing::debug!(client_id = session.0, %error, "invalid blood projection");
                    continue;
                }
            };
            actor.mailbox.send(body.clone(), Mode::Reliable, None);
            for observer in self.index.observers(session) {
                if let Some(viewer) = self.members.get(&observer) {
                    viewer
                        .mailbox
                        .send(body.clone(), Mode::Reliable, Some((actor.id, session)));
                }
            }
        }
    }
}

/// Deterministic selection and visibility checks.
#[cfg(test)]
#[path = "../../../../../tests/unit/udp/replication/services/status/blood.rs"]
mod tests;
