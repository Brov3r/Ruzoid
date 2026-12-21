//! Bounded outbound records, retransmission and local delivery reports.

use crate::{HALF, MASK, SessionError};
use protocol::raknet::{
    Ack, Channel, DataFlag, Datagram, DatagramId, Delivery, Fragment, GroupId, Mtu, Order,
    OrderIndex, Record, ReliableIndex, SequenceIndex,
};
use std::{collections::BTreeMap, time::Duration};

/// Maximum retained datagrams and undrained local notifications.
const LIMIT: usize = 1024;
/// Upper bound for an individual retransmission delay.
const MAX_RTO: Duration = Duration::from_secs(4);

/// Delivery policy for [crate::Session::send_with].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Discard on loss unless splitting requires reliability.
    Unreliable,
    /// Retry until acknowledged, without imposing order.
    Reliable,
    /// Deliver in order within one stream.
    Ordered(
        /// Independent ordering channel.
        Channel,
    ),
    /// Replace older updates within the current ordering position.
    Sequenced {
        /// Ordered stream sharing this position.
        channel: Channel,
        /// Retry missing updates, even when unsplit.
        reliable: bool,
    },
}

/// Caller-selected identifier unique until its [Receipt] is drained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceiptId(
    /// Local value never sent on the wire.
    pub u64,
);

/// Final disposition of a message requested through [crate::Session::send_with].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receipt {
    /// Identifier supplied by the caller.
    pub id: ReceiptId,
    /// True only when the peer acknowledged all parts.
    pub delivered: bool,
}

/// ACK-derived latency estimator, independent of opaque wire times.
#[derive(Default)]
pub(super) struct Latency {
    /// Smoothed round-trip estimate after the first unambiguous sample.
    pub(super) smoothed: Option<Duration>,
    /// Smoothed absolute error.
    deviation: Duration,
}

/// Integer duration arithmetic with a conservative initial timeout.
impl Latency {
    /// Incorporates one unambiguous `sample`, ignoring zero-resolution observations.
    pub(super) fn observe(&mut self, sample: Duration) {
        if sample.is_zero() {
            return;
        }
        let sample = sample.min(Duration::from_secs(30));
        if let Some(old) = self.smoothed {
            self.deviation = (3 * self.deviation + old.abs_diff(sample)) / 4;
            self.smoothed = Some((7 * old + sample) / 8);
        } else {
            self.smoothed = Some(sample);
            self.deviation = sample / 2;
        }
    }

    /// Returns the base retransmission timeout before per-record backoff.
    pub(super) fn timeout(&self) -> Duration {
        self.smoothed.map_or(Duration::from_secs(1), |mean| {
            (mean + 4 * self.deviation).clamp(Duration::from_millis(100), MAX_RTO)
        })
    }
}

/// One encoded record with a bounded history of attempts.
struct Pending {
    /// Original and subsequent datagram numbers, oldest first.
    attempts: Vec<DatagramId>,
    /// Current serialized datagram. Only its sequence changes on retry.
    packet: Vec<u8>,
    /// Monotonic time of the latest attempt.
    sent: Duration,
    /// Deadline of the current attempt.
    due: Duration,
    /// Optional local notification covering this whole message.
    receipt: Option<ReceiptId>,
    /// Reliable index, absent for loss-only notifications.
    reliable: Option<u32>,
    /// Split identifier reserved until completion.
    group: Option<GroupId>,
}

/// Independent counters and retransmission queue for one peer.
pub(super) struct Sender {
    /// First unsent datagram number.
    sequence: u32,
    /// Whether all wire numbers have already been assigned once.
    wrapped: bool,
    /// First unassigned reliable record number.
    reliable: u32,
    /// Ordering and sequencing positions by channel.
    order: BTreeMap<Channel, (u32, u32)>,
    /// Next fragment group identifier.
    group: u16,
    /// Remaining records and monitored unreliable attempts.
    pending: Vec<Pending>,
    /// Completed local receipts waiting for the owner.
    pub(super) receipts: Vec<Receipt>,
    /// Time supplied by the session owner.
    pub(super) now: Duration,
    /// Current latency estimator.
    pub(super) latency: Latency,
    /// Negotiated path size.
    pub(super) mtu: Mtu,
    /// Current admission window for reliable data.
    window: usize,
    /// Acknowledgements towards additive window growth.
    credit: usize,
    /// Earliest time to reduce the window again.
    reduce_after: Duration,
}

/// Initial window accommodates the recorded startup burst.
impl Default for Sender {
    fn default() -> Self {
        Self {
            sequence: 0,
            wrapped: false,
            reliable: 0,
            order: BTreeMap::new(),
            group: 0,
            pending: Vec::new(),
            receipts: Vec::new(),
            now: Duration::ZERO,
            latency: Latency::default(),
            mtu: Mtu::Large,
            window: 256,
            credit: 0,
            reduce_after: Duration::ZERO,
        }
    }
}

/// Per-peer send operations with at most one record per datagram.
impl Sender {
    /// Returns the outstanding reliable record count.
    pub(super) fn pending(&self) -> usize {
        self.pending.iter().filter(|p| p.reliable.is_some()).count()
    }

    /// Marks remaining receipt requests lost and releases retained payloads.
    pub(super) fn clear(&mut self) {
        while let Some(p) = self.pending.pop() {
            self.finish(p.receipt, false);
        }
    }

    /// Completes `receipt` once its last part retires with status `delivered`.
    fn finish(&mut self, receipt: Option<ReceiptId>, delivered: bool) {
        if let Some(id) = receipt
            && !self.pending.iter().any(|p| p.receipt == Some(id))
        {
            self.receipts.push(Receipt { id, delivered });
        }
    }

    /// Advances the datagram counter by `count` serialized attempts.
    fn advance(&mut self, count: u32) {
        self.wrapped |= self.sequence + count > MASK;
        self.sequence = (self.sequence + count) & MASK;
    }

    /// Applies `ranges` as positive feedback or schedules current attempts for `negative` feedback.
    ///
    /// # Errors
    ///
    /// Rejects unsent numbers before modifying the queue.
    pub(super) fn feedback(&mut self, ranges: &[Ack], negative: bool) -> Result<(), SessionError> {
        if !self.wrapped && ranges.iter().any(|a| a.last.0 >= self.sequence) {
            return Err(SessionError::Unsent);
        }
        let contains = |n: &DatagramId| {
            ranges
                .get(ranges.partition_point(|a| a.last < *n))
                .is_some_and(|a| a.first <= *n)
        };
        let mut sample = None;
        for i in (0..self.pending.len()).rev() {
            let Some(p) = self.pending.get_mut(i) else {
                return Err(SessionError::Conflict);
            };
            if negative {
                if p.attempts.last().is_some_and(contains) {
                    p.due = self.now;
                }
            } else if p.attempts.iter().any(contains) {
                if p.attempts.len() == 1 && sample.is_none() {
                    sample = Some(self.now.saturating_sub(p.sent));
                }
                if p.reliable.is_some() {
                    self.credit += 1;
                    if self.credit >= self.window {
                        self.window = (self.window + 1).min(LIMIT);
                        self.credit = 0;
                    }
                }
                let done = self.pending.swap_remove(i);
                self.finish(done.receipt, true);
            }
        }
        if let Some(sample) = sample {
            self.latency.observe(sample);
        }
        Ok(())
    }

    /// Emits up to 32 due retries, preserving reliable metadata.
    ///
    /// # Errors
    ///
    /// Exhaustion of the retry budget or sequence space terminates the session.
    pub(super) fn retry(&mut self) -> Result<Vec<Vec<u8>>, SessionError> {
        let mut out = Vec::new();
        let base = self.latency.timeout();
        for i in (0..self.pending.len()).rev() {
            let Some(p) = self.pending.get_mut(i) else {
                return Err(SessionError::Conflict);
            };
            if self.now < p.due {
                continue;
            }
            if p.reliable.is_none() {
                let lost = self.pending.swap_remove(i);
                self.finish(lost.receipt, false);
                continue;
            }
            if p.attempts.len() >= 9 {
                return Err(SessionError::Timeout);
            }
            if self.now >= self.reduce_after {
                self.window = (self.window / 2).max(64);
                self.credit = 0;
                self.reduce_after = self.now.saturating_add(base);
            }
            let [a, b, c, _] = self.sequence.to_le_bytes();
            p.packet
                .get_mut(1..4)
                .ok_or(SessionError::Conflict)?
                .copy_from_slice(&[a, b, c]);
            p.sent = self.now;
            p.due = self
                .now
                .saturating_add((base * (1u32 << p.attempts.len())).min(MAX_RTO));
            p.attempts.push(DatagramId(self.sequence));
            out.push(p.packet.clone());
            self.advance(1);
            if out.len() == 32 {
                break;
            }
        }
        Ok(out)
    }

    /// Sends `body` reliably, ordering it on `channel` when present.
    ///
    /// # Errors
    ///
    /// Propagates [Self::send] errors without consuming counters.
    pub(super) fn reliable(
        &mut self,
        body: &[u8],
        channel: Option<Channel>,
    ) -> Result<Vec<Vec<u8>>, SessionError> {
        self.send(body, channel.map_or(Mode::Reliable, Mode::Ordered), None)
    }

    /// Encodes `body` under `mode` and optionally tracks `receipt` until completion.
    ///
    /// # Errors
    ///
    /// Rejects excessive size, duplicate receipt identifiers, insufficient credit
    /// and index reuse before committing any counters.
    pub(super) fn send(
        &mut self,
        body: &[u8],
        mode: Mode,
        receipt: Option<ReceiptId>,
    ) -> Result<Vec<Vec<u8>>, SessionError> {
        let size = self.mtu.bytes() - 60;
        let parts = body.len().div_ceil(size);
        let count = u32::try_from(parts).map_err(|_| SessionError::Limit)?;
        if count == 0 || count > Fragment::MAX_PARTS {
            return Err(SessionError::Limit);
        }
        let group = (count > 1).then_some(GroupId(self.group));
        let reliable = group.is_some()
            || !matches!(
                mode,
                Mode::Unreliable
                    | Mode::Sequenced {
                        reliable: false,
                        ..
                    }
            );
        if let Some(id) = receipt
            && (self.receipts.iter().any(|r| r.id == id)
                || self.pending.iter().any(|p| p.receipt == receipt))
        {
            return Err(SessionError::Conflict);
        }
        if (reliable && self.pending() + parts > self.window)
            || ((reliable || receipt.is_some())
                && self.pending.len() + parts + self.receipts.len() > LIMIT)
            || self.pending.iter().any(|p| {
                (group.is_some() && group == p.group)
                    || (reliable
                        && p.reliable
                            .is_some_and(|r| (self.reliable.wrapping_sub(r) & MASK) + count > 2048))
                    || p.attempts
                        .first()
                        .is_some_and(|id| (self.sequence.wrapping_sub(id.0) & MASK) + count >= HALF)
            })
        {
            return Err(SessionError::Limit);
        }
        let position = match mode {
            Mode::Ordered(channel) | Mode::Sequenced { channel, .. } => {
                let (index, seq) = self.order.get(&channel).copied().unwrap_or_default();
                Some((
                    Order {
                        channel,
                        index: OrderIndex(index),
                    },
                    SequenceIndex(seq),
                ))
            }
            _ => None,
        };
        let mut packets = Vec::with_capacity(parts);
        for (index, chunk) in (0..count).zip(body.chunks(size)) {
            let id = ReliableIndex((self.reliable + index) & MASK);
            let delivery = match position {
                Some((order, _)) if matches!(mode, Mode::Ordered(_)) => Delivery::Ordered {
                    reliable: id,
                    order,
                },
                Some((order, sequence)) => Delivery::Sequenced {
                    reliable: reliable.then_some(id),
                    order,
                    sequence,
                },
                None if reliable => Delivery::Reliable(id),
                None => Delivery::Unreliable,
            };
            let fragment = group.map(|group| Fragment {
                count,
                group,
                index,
            });
            packets.push(
                Datagram::Data {
                    flag: DataFlag::Flag84,
                    sequence: DatagramId((self.sequence + index) & MASK),
                    records: vec![Record {
                        delivery,
                        fragment,
                        body: chunk,
                    }],
                }
                .encode_with_mtu(self.mtu)?,
            );
        }
        if reliable || receipt.is_some() {
            let due = self.now.saturating_add(self.latency.timeout());
            for (index, packet) in (0..count).zip(&packets) {
                self.pending.push(Pending {
                    attempts: vec![DatagramId((self.sequence + index) & MASK)],
                    sent: self.now,
                    due,
                    receipt,
                    reliable: reliable.then_some((self.reliable + index) & MASK),
                    packet: packet.clone(),
                    group,
                });
            }
        }
        self.advance(count);
        if reliable {
            self.reliable = (self.reliable + count) & MASK;
        }
        if group.is_some() {
            self.group = self.group.wrapping_add(1);
        }
        if let Some((order, seq)) = position {
            let next = if matches!(mode, Mode::Ordered(_)) {
                ((order.index.0 + 1) & MASK, 0)
            } else {
                (order.index.0, (seq.0 + 1) & MASK)
            };
            self.order.insert(order.channel, next);
        }
        Ok(packets)
    }
}

#[cfg(test)]
#[path = "../tests/unit/send.rs"]
mod tests;
