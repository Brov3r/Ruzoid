//! Private survivor status and nearby cosmetic effects from committed wounds.

mod blood;
mod movement;

use super::{Body, Channel, Duration, Error, Hub, Mode, Notice, OnlineId};
use crate::udp::join::wound::carry;
use protocol::{
    character::{Inventory, VitalsRevision},
    vitals::{Snapshot, State},
};

/// Keeps action-specific stat updates in the same private queue as completion.
impl super::Mailbox {
    /// Sends the private result of a committed `action` to `owner`.
    ///
    /// Derive the affected limb from the committed `inventory` only for
    /// dressing changes. Check capacity for any additional reliable `delta`
    /// and all `ordered` replies before publishing the first body. Return
    /// false if encoding or delivery failed and the session must reload.
    pub(in crate::udp::replication) fn committed_result(
        &self,
        inventory: &Inventory,
        owner: OnlineId,
        action: &crate::events::Action,
        delta: Option<Body>,
        ordered: Vec<(u8, Body)>,
    ) -> bool {
        use crate::events::Action;
        if let Action::Bandage { part, .. } | Action::RemoveBandage { part, .. } = action {
            if self.tx.capacity() <= ordered.len() + usize::from(delta.is_some()) {
                return false;
            }
            let limb = match inventory.sync_dressing(owner, *part) {
                Ok(body) => body,
                Err(error) => {
                    tracing::debug!(online_id = owner.0, part, %error, "invalid committed dressing");
                    return false;
                }
            };
            if self.private_reply(limb.into()).is_err() {
                return false;
            }
        }
        match delta {
            Some(body) => self.supplement(body, ordered),
            None => self.treatment(ordered),
        }
    }

    /// Releases an unordered reliable `delta` followed by the `ordered` replies.
    ///
    /// The tick is the sole sender. Return false without sending a prefix
    /// on insufficient capacity. A disconnected receiver requires a reload.
    pub(in crate::udp::replication) fn supplement(
        &self,
        delta: Body,
        ordered: Vec<(u8, Body)>,
    ) -> bool {
        self.tx.capacity() > ordered.len()
            && self.private_reply(delta).is_ok()
            && self.treatment(ordered)
    }
}

/// One validated generation of private snapshots for a single mailbox.
pub(super) struct Cache {
    /// Online identity encoded in every message.
    owner: OnlineId,
    /// Identifies the immutable save sections supplying the projections.
    revision: VitalsRevision,
    /// Conditional walk and run reports for the verified survivor subset.
    rates: Option<movement::Rates>,
    /// Ordered channel and shared wire body, shortest period first.
    packets: [(u8, Body); 5],
}

/// Encodes each immutable record at most once while it remains current.
impl Cache {
    /// Reads the projections for `owner` without copying `inventory`.
    ///
    /// # Errors
    ///
    /// Rejects invalid identities, unsupported body data, medication history
    /// or skill values. No partial set is published.
    fn read(owner: OnlineId, inventory: &Inventory) -> Result<Self, Error> {
        let encode = |state| {
            Snapshot {
                player: owner,
                state,
            }
            .encode()
            .map(Body::from)
            .map_err(|_| Error::Field)
        };
        let xp = inventory.experience().map_err(|_| Error::Field)?;
        let limit = carry(inventory, &xp)?;
        Ok(Self {
            owner,
            revision: inventory.vitals_revision(),
            rates: movement::Rates::read(owner, inventory, &xp, limit)?,
            packets: [
                (14, encode(State::Health(inventory.health()))?),
                (12, inventory.treatment_stats(owner)?.into()),
                (13, encode(inventory.entry_effects()?)?),
                (11, encode(State::Xp(xp))?),
                (10, inventory.damage_snapshot(owner, limit)?.into()),
            ],
        })
    }
}

/// Publishes committed status independently of gameplay decisions and receipts.
impl Hub {
    /// Refreshes the eligible owners once for periods crossed from `previous`
    /// to `elapsed` since world startup.
    ///
    /// Health is due every 500 ms, stats, effects and XP every second and
    /// full body damage and eligible movement rates every two seconds.
    /// Skip pending changes and busy or
    /// detached sessions. A delayed tick never produces catch-up bursts.
    pub(in crate::udp) fn owner_status(&mut self, previous: Duration, elapsed: Duration) {
        if elapsed.as_millis() / 500 <= previous.as_millis() / 500 {
            return;
        }
        self.floor_blood(blood::draw);
        let count = if elapsed.as_secs() / 2 > previous.as_secs() / 2 {
            5
        } else if elapsed.as_secs() > previous.as_secs() {
            4
        } else {
            1
        };
        for (&session, actor) in &mut self.members {
            let Some((_, inventory)) = &actor.inventory else {
                continue;
            };
            let mailbox = &mut actor.mailbox;
            if actor.changes.as_ref().is_none_or(|tx| tx.is_closed())
                || self.items.has_pending(session)
                || self.windows.timed(session)
                || mailbox.tx.capacity() != mailbox.tx.max_capacity()
            {
                continue;
            }
            let current = &mut mailbox.status;
            let cache = match current {
                Some(cache) if cache.owner == actor.id && cache.revision.matches(inventory) => {
                    cache
                }
                _ => match Cache::read(actor.id, inventory) {
                    Ok(fresh) => current.insert(fresh),
                    Err(error) => {
                        tracing::debug!(client_id = session.0, %error, "invalid owner status");
                        continue;
                    }
                },
            };
            let rates = if count == 5 && !actor.running && !mailbox.aimed {
                cache
                    .rates
                    .as_ref()
                    .and_then(|rates| rates.current(inventory, actor.position))
            } else {
                None
            };
            let Ok(permits) = mailbox
                .tx
                .try_reserve_many(count + usize::from(rates.is_some()))
            else {
                continue;
            };
            let packets = cache.packets.iter().take(count).chain(rates);
            for (permit, (channel, body)) in permits.zip(packets) {
                permit.send(Notice {
                    body: body.clone(),
                    mode: Mode::Ordered(Channel(*channel)),
                    subject: None,
                });
            }
        }
    }
}
