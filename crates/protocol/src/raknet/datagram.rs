//! Parsing and construction at the UDP payload boundary.

use super::{
    Ack, DataFlag, DatagramId, MAGIC, OpenConnectionRequest1, PROTOCOL, Record, ServerGuid,
    WireError,
    frame::{DATA_LIMIT, index, put_index},
    wire::{endpoint, finish, put_endpoint, take},
};
use std::net::SocketAddrV4;

/// Eight client identifier bytes compared across the second probe and connection request.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct ClientGuid(
    /// Opaque wire order, without numeric conversion.
    pub [u8; 8],
);

/// IPv4 path sizes probed by the Build 42 client, including UDP and IP headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u16)]
pub enum Mtu {
    /// Initial probe.
    #[default]
    Large = 1492,
    /// First fallback.
    Medium = 1200,
    /// Last fallback.
    Small = 576,
}

/// Wire and payload sizes used with [Datagram::encode_with_mtu].
impl Mtu {
    /// Returns the path size in bytes.
    pub fn bytes(self) -> usize {
        usize::from(self as u16)
    }

    /// Validates a negotiated BE16 `word`.
    ///
    /// # Errors
    ///
    /// Rejects sizes outside the three client probes.
    fn parse(word: [u8; 2]) -> Result<Self, WireError> {
        match u16::from_be_bytes(word) {
            1492 => Ok(Self::Large),
            1200 => Ok(Self::Medium),
            576 => Ok(Self::Small),
            _ => Err(WireError::UnsupportedMtu),
        }
    }
}

/// Offline rejection reported to the requesting peer. See [Datagram::Refused].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Refusal {
    /// Connection attempt failed.
    Failed = 0x11,
    /// Duplicate connection identity.
    AlreadyConnected = 0x12,
    /// All available slots are occupied.
    Full = 0x14,
    /// Address blocked by local policy.
    Banned = 0x17,
    /// The peer must use protocol 6.
    Incompatible = 0x19,
}

/// One offline, acknowledgement or connected datagram without UDP headers.
///
/// Records borrow their bodies from the input. No payload bytes appear in errors.
///
/// # Examples
///
/// ```
/// use protocol::raknet::{Ack, Datagram, DatagramId, WireError};
/// let bytes = [0xc0, 0, 1, 1, 0, 0, 0];
/// let ack = Ack { first: DatagramId(0), last: DatagramId(0) };
/// assert!(matches!(Datagram::decode(&bytes)?, Datagram::Ack(value) if value == ack));
/// assert_eq!(Datagram::Ack(ack).encode()?, bytes);
/// # Ok::<(), WireError>(())
/// ```
#[derive(PartialEq, Eq)]
pub enum Datagram<'a> {
    /// Standalone unconnected probe observed before the returning join.
    Ping {
        /// Bytes echoed in the pong.
        time: [u8; 8],
        /// Opaque final field, distinct from the subsequent connection GUID.
        tail: [u8; 8],
    },
    /// Standalone reply with the same server GUID as Reply 1.
    Pong {
        /// Bytes echoed from the ping.
        time: [u8; 8],
        /// Responding server identifier.
        server: ServerGuid,
    },
    /// Supported first probe, including the verified padding.
    Request1,
    /// Supported first reply.
    Reply1(
        /// Stable server identifier.
        ServerGuid,
    ),
    /// Client's confirmation of the probed server address and MTU.
    Request2 {
        /// Server endpoint as observed by the client.
        server: SocketAddrV4,
        /// Client identifier repeated in the connected request.
        client: ClientGuid,
    },
    /// Server's confirmation of the client address and MTU.
    Reply2 {
        /// Same identifier used in Reply 1.
        server: ServerGuid,
        /// Remote endpoint as observed by the server.
        client: SocketAddrV4,
    },
    /// Offline rejection with the responding server identity.
    Refused {
        /// Cause presented to the client.
        reason: Refusal,
        /// Same identity as both offline replies.
        server: ServerGuid,
    },
    /// Multiple disjoint positive acknowledgement intervals.
    Acks(
        /// Sorted ranges in wire order.
        Vec<Ack>,
    ),
    /// Missing datagrams reported by a peer.
    Nack(
        /// One or more sorted intervals.
        Vec<Ack>,
    ),
    /// One inclusive acknowledgement interval.
    Ack(
        /// Data sequence numbers in the opposite direction.
        Ack,
    ),
    /// One or more encapsulated records in wire order.
    Data {
        /// Outer byte preserved independently of the records.
        flag: DataFlag,
        /// Datagram number in the sender's sequence.
        sequence: DatagramId,
        /// Nonempty batch whose bodies borrow the input.
        records: Vec<Record<'a>>,
    },
}

/// Checks the marker at the current position and advances `input`.
///
/// # Errors
///
/// Rejects a missing, incomplete or incorrect marker.
fn marker(input: &mut &[u8]) -> Result<(), WireError> {
    *input = input.strip_prefix(&MAGIC).ok_or(WireError::InvalidMagic)?;
    Ok(())
}

/// Validates ordered, non-overlapping `ranges` without expanding them.
///
/// # Errors
///
/// Rejects empty or excessive batches and overlapping intervals.
fn validate(ranges: &[Ack]) -> Result<(), WireError> {
    if !(1..=64).contains(&ranges.len())
        || ranges
            .windows(2)
            .any(|pair| matches!(pair,[a,b] if a.last>=b.first))
    {
        return Err(WireError::Ack);
    }
    Ok(())
}

/// Exact-boundary codecs for datagrams with record bodies borrowed for `'a`.
impl<'a> Datagram<'a> {
    /// Decodes one whole `payload` and borrows any connected record bodies.
    ///
    /// # Errors
    ///
    /// Rejects unsupported IDs or layouts, invalid fields, truncation and trailing
    /// bytes. Data size is bounded before parsing records. See [`Datagram`].
    pub fn decode(payload: &'a [u8]) -> Result<Self, WireError> {
        let (packet, mtu) = Self::decode_with_mtu(payload)?;
        if mtu != Mtu::Large {
            return Err(WireError::UnsupportedMtu);
        }
        Ok(packet)
    }

    /// Returns the decoded `payload` and negotiated path size for offline exchanges.
    ///
    /// Messages without negotiation fields return [Mtu::Large]. The caller checks the session limit.
    ///
    /// # Errors
    ///
    /// Rejects invalid fields as in [Self::decode] and unknown path sizes.
    pub fn decode_with_mtu(payload: &'a [u8]) -> Result<(Self, Mtu), WireError> {
        let mut mtu = Mtu::Large;
        let mut input = payload;
        let [id] = take(&mut input)?;
        let result = match id {
            0x01 => {
                let time = take(&mut input)?;
                marker(&mut input)?;
                Self::Ping {
                    time,
                    tail: take(&mut input)?,
                }
            }
            0x1c => {
                let time = take(&mut input)?;
                let server = ServerGuid(take(&mut input)?);
                marker(&mut input)?;
                Self::Pong { time, server }
            }
            0x05 => {
                mtu = match payload.len() {
                    1464 => Mtu::Large,
                    1172 => Mtu::Medium,
                    548 => Mtu::Small,
                    _ => return Err(WireError::UnsupportedMtu),
                };
                marker(&mut input)?;
                let [version] = take(&mut input)?;
                if input.iter().any(|b| *b != 0) {
                    return Err(WireError::NonZeroPadding);
                }
                if version != PROTOCOL {
                    return Err(WireError::UnsupportedProtocol);
                }
                return Ok((Self::Request1, mtu));
            }
            0x06 => {
                marker(&mut input)?;
                let guid = ServerGuid(take(&mut input)?);
                if take(&mut input)? != [0] {
                    return Err(WireError::UnsupportedSecurity);
                }
                mtu = Mtu::parse(take(&mut input)?)?;
                Self::Reply1(guid)
            }
            0x07 => {
                marker(&mut input)?;
                let server = endpoint(&mut input)?;
                mtu = Mtu::parse(take(&mut input)?)?;
                Self::Request2 {
                    server,
                    client: ClientGuid(take(&mut input)?),
                }
            }
            0x08 => {
                marker(&mut input)?;
                let server = ServerGuid(take(&mut input)?);
                let client = endpoint(&mut input)?;
                mtu = Mtu::parse(take(&mut input)?)?;
                if take(&mut input)? != [0] {
                    return Err(WireError::UnsupportedSecurity);
                }
                Self::Reply2 { server, client }
            }
            0x11 | 0x12 | 0x14 | 0x17 | 0x19 => {
                let reason = match id {
                    0x11 => Refusal::Failed,
                    0x12 => Refusal::AlreadyConnected,
                    0x14 => Refusal::Full,
                    0x17 => Refusal::Banned,
                    _ => {
                        if take(&mut input)? != [PROTOCOL] {
                            return Err(WireError::UnsupportedProtocol);
                        }
                        Refusal::Incompatible
                    }
                };
                marker(&mut input)?;
                Self::Refused {
                    reason,
                    server: ServerGuid(take(&mut input)?),
                }
            }
            0xc0 | 0xa0 => {
                let count = usize::from(u16::from_be_bytes(take(&mut input)?));
                if !(1..=64).contains(&count) || input.len() < count * 4 {
                    return Err(WireError::Ack);
                }
                let ranges = (0..count)
                    .map(|_| Ack::read(&mut input))
                    .collect::<Result<Vec<_>, _>>()?;
                validate(&ranges)?;
                match (id, ranges.as_slice()) {
                    (0xa0, _) => Self::Nack(ranges),
                    (_, [one]) => Self::Ack(*one),
                    _ => Self::Acks(ranges),
                }
            }
            0x84 | 0x8c => {
                if payload.len() > DATA_LIMIT {
                    return Err(WireError::DataSize);
                }
                let flag = if id == 0x84 {
                    DataFlag::Flag84
                } else {
                    DataFlag::Flag8c
                };
                let sequence = DatagramId(index(&mut input)?);
                if input.is_empty() {
                    return Err(WireError::DataSize);
                }
                let mut records = Vec::new();
                while !input.is_empty() {
                    records.push(Record::read(&mut input)?);
                }
                Self::Data {
                    flag,
                    sequence,
                    records,
                }
            }
            _ => return Err(WireError::UnexpectedId),
        };
        finish(input)?;
        Ok((result, mtu))
    }

    /// Returns one complete UDP payload in the captured wire format.
    ///
    /// # Errors
    ///
    /// Rejects invalid intervals, empty batches, out-of-range indices, oversized
    /// records or inconsistent fragment metadata. See [`Datagram`].
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        self.encode_with_mtu(Mtu::Large)
    }

    /// Encodes this [Datagram] for the negotiated `mtu`.
    ///
    /// # Errors
    ///
    /// Returns the errors of [Self::encode] or rejects oversized connected payloads.
    pub fn encode_with_mtu(&self, mtu: Mtu) -> Result<Vec<u8>, WireError> {
        let word = (mtu as u16).to_be_bytes();
        let mut out = Vec::new();
        match self {
            Self::Ping { time, tail } => {
                out.push(1);
                out.extend(time);
                out.extend(MAGIC);
                out.extend(tail);
            }
            Self::Pong { time, server } => {
                out.push(0x1c);
                out.extend(time);
                out.extend(server.0);
                out.extend(MAGIC);
            }
            Self::Request1 => {
                out = OpenConnectionRequest1.encode().to_vec();
                out.truncate(mtu.bytes() - 28);
            }
            Self::Reply1(server) => {
                out.push(6);
                out.extend(MAGIC);
                out.extend(server.0);
                out.push(0);
                out.extend(word);
            }
            Self::Request2 { server, client } => {
                out.push(7);
                out.extend(MAGIC);
                put_endpoint(&mut out, *server);
                out.extend(word);
                out.extend(client.0);
            }
            Self::Reply2 { server, client } => {
                out.push(8);
                out.extend(MAGIC);
                out.extend(server.0);
                put_endpoint(&mut out, *client);
                out.extend(word);
                out.push(0);
            }
            Self::Refused { reason, server } => {
                out.push(*reason as u8);
                if *reason == Refusal::Incompatible {
                    out.push(PROTOCOL);
                }
                out.extend(MAGIC);
                out.extend(server.0);
            }
            Self::Acks(ranges) | Self::Nack(ranges) => {
                validate(ranges)?;
                if matches!(self, Self::Acks(_)) && ranges.len() == 1 {
                    return Err(WireError::Ack);
                }
                out.push(if matches!(self, Self::Nack(_)) {
                    0xa0
                } else {
                    0xc0
                });
                out.extend(
                    u16::try_from(ranges.len())
                        .map_err(|_| WireError::Ack)?
                        .to_be_bytes(),
                );
                for range in ranges {
                    range.write(&mut out)?;
                }
            }
            Self::Ack(ack) => {
                out.extend([0xc0, 0, 1]);
                ack.write(&mut out)?;
            }
            Self::Data {
                sequence,
                flag,
                records,
            } => {
                if records.is_empty() {
                    return Err(WireError::DataSize);
                }
                out.push(match flag {
                    DataFlag::Flag84 => 0x84,
                    DataFlag::Flag8c => 0x8c,
                });
                put_index(&mut out, sequence.0)?;
                for record in records {
                    record.write(&mut out)?;
                }
            }
        }
        if out.len() > mtu.bytes() - 28 {
            return Err(WireError::DataSize);
        }
        Ok(out)
    }
}
