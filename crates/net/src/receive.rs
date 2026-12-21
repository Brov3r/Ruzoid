//! Bounded duplicate suppression, reassembly and per-channel delivery.

use crate::{HALF, MASK, SessionError};
use protocol::raknet::{
    Ack, Channel, DatagramId, Delivery, Fragment, GroupId, Order, OrderIndex, Record, SequenceIndex,
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// Maximum forward distance in either independent receive window.
const WINDOW: u32 = 2048;
/// Simultaneous incomplete messages per peer.
const GROUP_LIMIT: usize = 16;
/// Total complete bodies waiting for a channel gap.
const QUEUE_LIMIT: usize = 32;

/// Zero-based receive window. Retired entries consume no memory.
#[derive(Default)]
struct Window {
    /// First missing number, modulo 2²⁴.
    next: u32,
    /// Later numbers already seen within the local window.
    ahead: BTreeSet<u32>,
}

/// Sliding window for validated 24-bit values.
impl Window {
    /// Returns true once per `number` and advances past any contiguous prefix.
    ///
    /// # Errors
    ///
    /// Rejects jumps outside the receive budget before storing the number.
    fn admit(&mut self, number: u32) -> Result<bool, SessionError> {
        let distance = number.wrapping_sub(self.next) & MASK;
        if distance >= HALF {
            return Ok(false);
        }
        if distance >= WINDOW {
            return Err(SessionError::Limit);
        }
        if !self.ahead.insert(number) {
            return Ok(false);
        }
        while self.ahead.remove(&self.next) {
            self.next = (self.next + 1) & MASK;
        }
        Ok(true)
    }
}

/// Highest datagram frontier and still-fillable holes in its trailing window.
#[derive(Default)]
struct History {
    /// Next new sequence.
    next: u32,
    /// Recent gaps, independent of reliable retransmission indices.
    missing: BTreeSet<u32>,
}

/// Sliding datagram history, independent of reliable delivery.
impl History {
    /// Records `number` and returns whether to process it and any newly exposed gaps.
    ///
    /// # Errors
    ///
    /// Rejects forward jumps outside the local window.
    fn admit(&mut self, number: u32) -> Result<(bool, Vec<Ack>), SessionError> {
        let distance = number.wrapping_sub(self.next) & MASK;
        if distance >= HALF {
            return Ok((self.missing.remove(&number), Vec::new()));
        }
        if distance >= WINDOW {
            return Err(SessionError::Limit);
        }
        let mut gaps = Vec::new();
        if distance != 0 {
            if number < self.next {
                if number != 0 {
                    gaps.push(Ack {
                        first: DatagramId(0),
                        last: DatagramId(number - 1),
                    });
                }
                gaps.push(Ack {
                    first: DatagramId(self.next),
                    last: DatagramId(MASK),
                });
            } else {
                gaps.push(Ack {
                    first: DatagramId(self.next),
                    last: DatagramId(number - 1),
                });
            }
            self.missing
                .extend((0..distance).map(|offset| (self.next + offset) & MASK));
        }
        self.next = (number + 1) & MASK;
        self.missing
            .retain(|n| self.next.wrapping_sub(*n) & MASK <= WINDOW);
        Ok((true, gaps))
    }
}

/// One incomplete body. Only received parts have allocated storage.
struct Assembly {
    /// Number of distinct positions required for completion.
    count: u32,
    /// Common delivery metadata of all parts.
    order: Option<Order>,
    /// Shared update number for sequenced groups.
    sequence: Option<SequenceIndex>,
    /// Time of first arrival on the owner's monotonic clock.
    started: Duration,
    /// Received bodies sorted by fragment index.
    parts: BTreeMap<u32, Vec<u8>>,
}

/// Incoming state for a single peer, discarded on any receive error.
#[derive(Default)]
pub(super) struct Receiver {
    /// Datagram numbers across all delivery modes.
    datagrams: History,
    /// Record numbers across all reliable channels.
    reliable: Window,
    /// Active split messages.
    groups: BTreeMap<GroupId, Assembly>,
    /// First unreleased index per channel.
    next: BTreeMap<Channel, u32>,
    /// Next admissible sequence per active position.
    updates: BTreeMap<Channel, u32>,
    /// Most recent future update per position.
    future: BTreeMap<(Channel, OrderIndex), (SequenceIndex, Vec<u8>)>,
    /// Complete bodies waiting for predecessors.
    waiting: BTreeMap<(Channel, OrderIndex), Vec<u8>>,
}

/// Single-direction delivery for records already checked by the wire codec.
impl Receiver {
    /// Returns whether any group has remained incomplete for ten seconds at `now`.
    pub(super) fn expired(&self, now: Duration) -> bool {
        self.groups
            .values()
            .any(|g| now.saturating_sub(g.started) >= Duration::from_secs(10))
    }

    /// Returns newly deliverable bodies from `records` in datagram `sequence`.
    /// Appends newly discovered gaps to `gaps` and timestamps fragments with `now`.
    /// A duplicate yields no messages and still needs an ACK.
    ///
    /// # Errors
    ///
    /// An inconsistent group or exceeded budget invalidates the receiver.
    /// The caller must discard all its state on error.
    pub(super) fn receive(
        &mut self,
        sequence: DatagramId,
        records: Vec<Record<'_>>,
        now: Duration,
        gaps: &mut Vec<Ack>,
    ) -> Result<Vec<Vec<u8>>, SessionError> {
        let mut ready = Vec::new();
        let (new, missing) = self.datagrams.admit(sequence.0)?;
        *gaps = missing;
        if !new {
            return Ok(ready);
        }
        for record in records {
            let (reliable, order, update) = match record.delivery {
                Delivery::Unreliable => (None, None, None),
                Delivery::Reliable(id) => (Some(id), None, None),
                Delivery::Ordered { reliable, order } => (Some(reliable), Some(order), None),
                Delivery::Sequenced {
                    reliable,
                    order,
                    sequence,
                } => (reliable, Some(order), Some(sequence)),
            };
            if let Some(id) = reliable
                && !self.reliable.admit(id.0)?
            {
                continue;
            }
            let body = if let Some(part) = record.fragment {
                let Some(body) = self.assemble(part, order, update, now, record.body)? else {
                    continue;
                };
                body
            } else {
                record.body.to_vec()
            };
            if let Some(order) = order {
                self.release(order, update, body, &mut ready)?;
            } else {
                ready.push(body);
            }
        }
        Ok(ready)
    }

    /// Retains `bytes` at `part` and returns the joined body when every part
    /// with the same `order` and `sequence` has arrived. `now` starts the expiry clock.
    ///
    /// # Errors
    ///
    /// Rejects too many groups, inconsistent metadata or repeated positions
    /// under a new reliable index. Any error invalidates this receiver.
    fn assemble(
        &mut self,
        part: Fragment,
        order: Option<Order>,
        sequence: Option<SequenceIndex>,
        now: Duration,
        bytes: &[u8],
    ) -> Result<Option<Vec<u8>>, SessionError> {
        if self.groups.len() >= GROUP_LIMIT && !self.groups.contains_key(&part.group) {
            return Err(SessionError::Limit);
        }
        let group = self.groups.entry(part.group).or_insert_with(|| Assembly {
            count: part.count,
            started: now,
            sequence,
            order,
            parts: BTreeMap::new(),
        });
        if group.count != part.count
            || group.sequence != sequence
            || group.order != order
            || group.parts.contains_key(&part.index)
        {
            return Err(SessionError::Conflict);
        }
        group.parts.insert(part.index, bytes.to_vec());
        if u32::try_from(group.parts.len()) != Ok(group.count) {
            return Ok(None);
        }
        let complete = self
            .groups
            .remove(&part.group)
            .ok_or(SessionError::Conflict)?;
        Ok(Some(complete.parts.into_values().flatten().collect()))
    }

    /// Queues `body` at `order` with optional update `sequence` or appends the newly contiguous run to `ready`.
    ///
    /// # Errors
    ///
    /// Rejects excessive gaps, conflicting positions or a full queue.
    /// The receiver must be discarded on failure.
    fn release(
        &mut self,
        order: Order,
        sequence: Option<SequenceIndex>,
        body: Vec<u8>,
        ready: &mut Vec<Vec<u8>>,
    ) -> Result<(), SessionError> {
        let next = self.next.entry(order.channel).or_default();
        let index = order.index.0;
        let ahead = index.wrapping_sub(*next) & MASK;
        if ahead >= HALF {
            return Ok(());
        }
        if ahead >= WINDOW {
            return Err(SessionError::Limit);
        }
        let key = (order.channel, order.index);
        let full = self.waiting.len() + self.future.len() >= QUEUE_LIMIT;
        if let Some(seq) = sequence {
            if ahead == 0 {
                let expected = self.updates.entry(order.channel).or_default();
                if seq.0.wrapping_sub(*expected) & MASK < HALF {
                    *expected = (seq.0 + 1) & MASK;
                    ready.push(body);
                }
            } else if let Some(previous) = self.future.get_mut(&key) {
                if (1..HALF).contains(&(seq.0.wrapping_sub(previous.0.0) & MASK)) {
                    *previous = (seq, body);
                }
            } else if full {
                return Err(SessionError::Limit);
            } else {
                self.future.insert(key, (seq, body));
            }
            return Ok(());
        }
        if ahead != 0 {
            if full {
                return Err(SessionError::Limit);
            }
            if self.waiting.insert(key, body).is_some() {
                return Err(SessionError::Conflict);
            }
            return Ok(());
        }
        ready.push(body);
        loop {
            *next = (*next + 1) & MASK;
            self.updates.remove(&order.channel);
            let key = (order.channel, OrderIndex(*next));
            if let Some((seq, update)) = self.future.remove(&key) {
                self.updates.insert(order.channel, (seq.0 + 1) & MASK);
                ready.push(update);
            }
            let Some(message) = self.waiting.remove(&key) else {
                break;
            };
            ready.push(message);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/receive.rs"]
mod tests;
