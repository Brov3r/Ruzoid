//! Little-endian transport indices, feedback intervals and borrowed records.

use super::{WireError, wire::take};

/// Largest observed connected UDP payload in bytes.
pub(super) const DATA_LIMIT: usize = 1459;

/// One sequence number in a single direction's datagram stream.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct DatagramId(
    /// Zero-based index, checked for 24-bit fit on encoding.
    pub u32,
);

/// One reliable record index independent of the datagram sequence.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct ReliableIndex(
    /// Zero-based index, checked for 24-bit fit on encoding.
    pub u32,
);

/// A message's position within its ordering channel.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct OrderIndex(
    /// Zero-based index shared by all fragments of an ordered message.
    pub u32,
);

/// Independent ordered delivery stream within one peer direction.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Channel(
    /// Wire channel byte.
    pub u8,
);

/// Identifies one split message in the peer's current stream.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct GroupId(
    /// Group identifier encoded as a big-endian word.
    pub u16,
);

/// The outer data flag, preserved without guessing the meaning of its varying bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataFlag {
    /// Wire byte `84` in hexadecimal.
    Flag84,
    /// Wire byte `8c` in hexadecimal.
    Flag8c,
}

/// Reads a little-endian 24-bit number from `input`.
///
/// # Errors
///
/// Returns [`WireError::Truncated`] if fewer than three bytes remain.
pub(super) fn index(input: &mut &[u8]) -> Result<u32, WireError> {
    let [a, b, c] = take(input)?;
    Ok(u32::from_le_bytes([a, b, c, 0]))
}

/// Appends `value` to `out` in little-endian 24-bit order.
///
/// # Errors
///
/// Refuses values above 0xffffff instead of truncating the high byte.
pub(super) fn put_index(out: &mut Vec<u8>, value: u32) -> Result<(), WireError> {
    let [a, b, c, 0] = value.to_le_bytes() else {
        return Err(WireError::Index);
    };
    out.extend([a, b, c]);
    Ok(())
}

/// One inclusive range acknowledged by the peer. See [`super::Datagram`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ack {
    /// First acknowledged datagram number.
    pub first: DatagramId,
    /// Last number, equal to `first` for a singleton.
    pub last: DatagramId,
}

/// Conversion between the captured ACK body and an interval without expanding it.
impl Ack {
    /// Reads the tag and endpoints from `input` following the ACK ID.
    ///
    /// # Errors
    ///
    /// Rejects truncated input, unknown tags and nonascending ranges.
    pub(super) fn read(input: &mut &[u8]) -> Result<Self, WireError> {
        let [tag] = take(input)?;
        let first = DatagramId(index(input)?);
        let last = match tag {
            1 => first,
            0 => {
                let last = DatagramId(index(input)?);
                if last <= first {
                    return Err(WireError::Ack);
                }
                last
            }
            _ => return Err(WireError::Ack),
        };
        Ok(Self { first, last })
    }

    /// Appends the form and endpoints to `out`.
    ///
    /// # Errors
    ///
    /// Rejects reversed intervals and numbers wider than 24 bits.
    pub(super) fn write(self, out: &mut Vec<u8>) -> Result<(), WireError> {
        if self.last < self.first {
            return Err(WireError::Ack);
        }
        out.push(u8::from(self.first == self.last));
        put_index(out, self.first.0)?;
        if self.last != self.first {
            put_index(out, self.last.0)?;
        }
        Ok(())
    }
}

/// Delivery position for a complete message, shared by all its fragments.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Order {
    /// Channel whose next expected position controls release.
    pub channel: Channel,
    /// Position in that channel.
    pub index: OrderIndex,
}

/// Update number within one channel and ordering position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SequenceIndex(
    /// Little-endian 24-bit sequencing field.
    pub u32,
);

/// Metadata selected by the record's reliability bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Delivery {
    /// No reliable index or ordering metadata.
    Unreliable,
    /// Duplicate detection without an ordering channel.
    Reliable(
        /// Index of this individual record.
        ReliableIndex,
    ),
    /// A newer update supersedes an older one in this position.
    Sequenced {
        /// Present for reliable updates, including all split updates.
        reliable: Option<ReliableIndex>,
        /// Update number within the ordering position.
        sequence: SequenceIndex,
        /// Ordering position shared with the next ordered message.
        order: Order,
    },
    /// Reliable delivery ordered independently per channel.
    Ordered {
        /// Reliable index of this individual record.
        reliable: ReliableIndex,
        /// Ordering position of the whole message.
        order: Order,
    },
}

/// Metadata for one part of a larger message. See [`Record`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fragment {
    /// Total number of parts in the group.
    pub count: u32,
    /// Identifier shared by all parts in the sending direction.
    pub group: GroupId,
    /// Zero-based position, strictly less than `count`.
    pub index: u32,
}

/// Local resource limits applied before retaining fragment bytes.
impl Fragment {
    /// Upper bound on pieces per message, a local policy.
    pub const MAX_PARTS: u32 = 64;
    /// Largest observed fragment body size in bytes.
    pub const MAX_BYTES: usize = 1432;

    /// Checks membership and the part's byte count `len`.
    ///
    /// # Errors
    ///
    /// Rejects singleton or oversized groups, out-of-range indices and oversized pieces.
    fn validate(self, len: usize) -> Result<(), WireError> {
        if !(2..=Self::MAX_PARTS).contains(&self.count)
            || self.index >= self.count
            || len > Self::MAX_BYTES
        {
            return Err(WireError::Fragment);
        }
        Ok(())
    }
}

/// One encapsulated record borrowing only its body from the UDP payload.
///
/// Decoding leaves application bytes opaque. Use [`super::Control`] only for
/// complete control messages. See [`super::Datagram`] for an example.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    /// Indices used for duplicate detection and ordered delivery.
    pub delivery: Delivery,
    /// Split metadata, absent on a complete message.
    pub fragment: Option<Fragment>,
    /// Nonempty message storage (nine bits for the password refusal) or fragment, potentially containing secrets.
    pub body: &'a [u8],
}

/// Reads one record at a time with all body borrows tied to the input lifetime.
impl<'a> Record<'a> {
    /// Consumes one header and its declared body from `input`.
    ///
    /// # Errors
    ///
    /// Rejects unknown flags, truncated fields, invalid splits and empty records.
    /// Only the nine-bit password rejection may be unaligned.
    pub(super) fn read(input: &mut &'a [u8]) -> Result<Self, WireError> {
        let [flags, hi, lo] = take(input)?;
        let bits = u16::from_be_bytes([hi, lo]);
        let refusal = flags == 0x40 && bits == 9;
        if bits == 0 || (!bits.is_multiple_of(8) && !refusal) {
            return Err(WireError::Record);
        }
        let len = usize::from(bits.div_ceil(8));
        let delivery = match flags {
            0 => Delivery::Unreliable,
            0x20 | 0x80 | 0x90 => Delivery::Sequenced {
                reliable: if flags == 0x20 {
                    None
                } else {
                    Some(ReliableIndex(index(input)?))
                },
                sequence: SequenceIndex(index(input)?),
                order: Order {
                    index: OrderIndex(index(input)?),
                    channel: Channel(u8::from_be_bytes(take(input)?)),
                },
            },
            0x40 | 0x50 => Delivery::Reliable(ReliableIndex(index(input)?)),
            0x60 | 0x70 => Delivery::Ordered {
                reliable: ReliableIndex(index(input)?),
                order: Order {
                    index: OrderIndex(index(input)?),
                    channel: Channel(u8::from_be_bytes(take(input)?)),
                },
            },
            _ => return Err(WireError::Record),
        };
        let fragment = if flags & 0x10 != 0 {
            let part = Fragment {
                count: u32::from_be_bytes(take(input)?),
                group: GroupId(u16::from_be_bytes(take(input)?)),
                index: u32::from_be_bytes(take(input)?),
            };
            part.validate(len)?;
            Some(part)
        } else {
            None
        };
        let (body, rest) = input.split_at_checked(len).ok_or(WireError::Truncated)?;
        if refusal != (body == [0x18, 8] && flags == 0x40) {
            return Err(WireError::Record);
        }
        *input = rest;
        Ok(Self {
            delivery,
            fragment,
            body,
        })
    }

    /// Appends this record to a bounded data datagram `out`.
    ///
    /// # Errors
    ///
    /// Rejects invalid delivery combinations, oversized indices or a body that exceeds
    /// the remaining budget. The caller discards the partial datagram on error.
    pub(super) fn write(&self, out: &mut Vec<u8>) -> Result<(), WireError> {
        let flags = match (self.delivery, self.fragment.is_some()) {
            (Delivery::Unreliable, false) => 0,
            (Delivery::Sequenced { reliable: None, .. }, false) => 0x20,
            (
                Delivery::Sequenced {
                    reliable: Some(_), ..
                },
                false,
            ) => 0x80,
            (
                Delivery::Sequenced {
                    reliable: Some(_), ..
                },
                true,
            ) => 0x90,
            (Delivery::Unreliable, true) | (Delivery::Sequenced { reliable: None, .. }, true) => {
                return Err(WireError::Fragment);
            }
            (Delivery::Reliable(_), false) => 0x40,
            (Delivery::Reliable(_), true) => 0x50,
            (Delivery::Ordered { .. }, false) => 0x60,
            (Delivery::Ordered { .. }, true) => 0x70,
        };
        if self.body.is_empty() {
            return Err(WireError::Record);
        }
        let bits = u16::try_from(self.body.len())
            .ok()
            .and_then(|n| n.checked_mul(8))
            .ok_or(WireError::DataSize)?;
        out.push(flags);
        let bits = if flags == 0x40 && self.body == [0x18, 8] {
            9
        } else {
            bits
        };
        out.extend(bits.to_be_bytes());
        match self.delivery {
            Delivery::Unreliable => {}
            Delivery::Reliable(id) => put_index(out, id.0)?,
            Delivery::Sequenced {
                reliable,
                sequence,
                order,
            } => {
                if let Some(id) = reliable {
                    put_index(out, id.0)?;
                }
                put_index(out, sequence.0)?;
                put_index(out, order.index.0)?;
                out.push(order.channel.0);
            }
            Delivery::Ordered { reliable, order } => {
                put_index(out, reliable.0)?;
                put_index(out, order.index.0)?;
                out.push(order.channel.0);
            }
        }
        if let Some(part) = self.fragment {
            part.validate(self.body.len())?;
            out.extend(part.count.to_be_bytes());
            out.extend(part.group.0.to_be_bytes());
            out.extend(part.index.to_be_bytes());
        }
        if self.body.len() > DATA_LIMIT.saturating_sub(out.len()) {
            return Err(WireError::DataSize);
        }
        out.extend_from_slice(self.body);
        Ok(())
    }
}
