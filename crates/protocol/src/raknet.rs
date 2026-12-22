//! RakNet datagrams, reliability records and connected control messages.
//!
//! The fixed probe helpers use MTU 1,492. Use [Datagram::decode_with_mtu] for fallback sizes. See the [crate example](crate) for a complete request and reply.
//!
//! # Examples
//!
//! An ordered split message carries separate datagram, reliable and ordering
//! numbers. All pieces of the message share its ordering position.
//!
//! ```
//! use protocol::raknet::{
//!     Channel, DataFlag, Datagram, DatagramId, Delivery, Fragment, GroupId,
//!     Order, OrderIndex, Record, ReliableIndex, WireError,
//! };
//! let record = Record {
//!     delivery: Delivery::Ordered {
//!         reliable: ReliableIndex(483),
//!         order: Order { channel: Channel(10), index: OrderIndex(0) },
//!     },
//!     fragment: Some(Fragment { count: 2, group: GroupId(6), index: 0 }),
//!     body: &[0; Fragment::MAX_BYTES],
//! };
//! let data = Datagram::Data {
//!     flag: DataFlag::Flag8c,
//!     sequence: DatagramId(469),
//!     records: vec![record],
//! };
//! let bytes = data.encode()?;
//! assert_eq!(bytes.len(), 1456);
//! assert!(Datagram::decode(&bytes)? == data);
//! # Ok::<(), WireError>(())
//! ```

mod control;
mod datagram;
mod frame;
mod wire;

/// Backwards-compatible name for decoding failures.
pub use WireError as DecodeError;
/// Connected control codec, address slots and server-assigned transport index.
pub use control::{AddressList, Control, SystemIndex};
/// Complete UDP payloads and opaque client identifiers.
pub use datagram::{ClientGuid, Datagram, Mtu, Refusal};
/// Reliability headers and distinct transport counters.
pub use frame::{
    Ack, Channel, DataFlag, DatagramId, Delivery, Fragment, GroupId, Order, OrderIndex, Record,
    ReliableIndex, SequenceIndex,
};

use thiserror::Error;

/// Offline marker shared by the status and connection exchanges.
const MAGIC: [u8; 16] = [
    0x00, 0xff, 0xff, 0x00, 0xfe, 0xfe, 0xfe, 0xfe, 0xfd, 0xfd, 0xfd, 0xfd, 0x12, 0x34, 0x56, 0x78,
];

/// Combined size of the message ID and offline marker in bytes.
const HEADER_LEN: usize = 1 + MAGIC.len();

/// RakNet protocol byte present in both probes.
const PROTOCOL: u8 = 0x06;

/// Big-endian MTU value returned by the official server in both replies.
const MTU: [u8; 2] = 1492_u16.to_be_bytes();

/// Reason a message falls outside the captured transport profile.
///
/// Errors retain no payload or peer identifiers. See [`OpenConnectionRequest1::decode`]
/// and [`OpenConnectionReply1::decode`] for validation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WireError {
    /// The complete UDP payload is shorter or longer than the supported message.
    #[error("expected {expected} payload bytes, received {actual}")]
    InvalidLength {
        /// Required byte count, excluding network headers.
        expected: usize,
        /// Byte count supplied by the caller.
        actual: usize,
    },
    /// The leading byte identifies a different message.
    #[error("unexpected RakNet message ID")]
    UnexpectedId,
    /// The expected sixteen-byte offline marker is missing or incorrect.
    #[error("invalid RakNet offline marker")]
    InvalidMagic,
    /// The probe uses a different transport protocol version.
    #[error("unsupported RakNet protocol version")]
    UnsupportedProtocol,
    /// The probe contains a nonzero byte after the protocol version.
    #[error("nonzero RakNet probe padding")]
    NonZeroPadding,
    /// The reply uses a security flag outside the observed layout.
    #[error("unsupported RakNet security flag")]
    UnsupportedSecurity,
    /// The reply advertises a different MTU.
    #[error("unsupported RakNet MTU")]
    UnsupportedMtu,
    /// A required field or record body ended early.
    #[error("truncated RakNet field")]
    Truncated,
    /// Bytes remain after a complete fixed-layout message.
    #[error("trailing RakNet bytes")]
    Trailing,
    /// The address family is outside the IPv4 profile.
    #[error("unsupported RakNet address family")]
    AddressFamily,
    /// An observed constant field has an unsupported value.
    #[error("unsupported RakNet control layout")]
    ControlLayout,
    /// Feedback count, interval or order is invalid.
    #[error("unsupported or invalid RakNet acknowledgement")]
    Ack,
    /// An integer cannot fit the 24-bit wire field.
    #[error("RakNet index outside 24-bit range")]
    Index,
    /// The data datagram is empty or exceeds the local size budget.
    #[error("invalid RakNet data datagram size")]
    DataSize,
    /// The reliability bits or message length are unsupported.
    #[error("unsupported RakNet record layout")]
    Record,
    /// Split metadata exceeds the local limits or contradicts the record.
    #[error("invalid RakNet fragment")]
    Fragment,
}

/// Returns the fixed-size body of `payload` after validating the offline header.
///
/// `N` counts body bytes. The entire datagram must match that size plus the
/// header, starting with the expected `id`. The result borrows the input.
///
/// # Errors
///
/// Checks total length first, then the message ID and offline marker.
fn body<const N: usize>(payload: &[u8], id: u8) -> Result<&[u8; N], DecodeError> {
    let length_error = DecodeError::InvalidLength {
        expected: HEADER_LEN + N,
        actual: payload.len(),
    };
    if payload.len() != HEADER_LEN + N {
        return Err(length_error);
    }
    payload
        .strip_prefix(&[id])
        .ok_or(DecodeError::UnexpectedId)?
        .strip_prefix(&MAGIC)
        .ok_or(DecodeError::InvalidMagic)?
        .try_into()
        .map_err(|_| length_error)
}

/// The client's first offline connection probe, with no variable fields in this profile.
///
/// The payload has 1,446 zero padding bytes after its protocol byte. See the
/// [crate example](crate) for how to validate it before replying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenConnectionRequest1;

/// Encoding and validation of the captured client probe.
impl OpenConnectionRequest1 {
    /// Complete UDP payload size in bytes, excluding IPv4 and UDP headers.
    pub const LEN: usize = 1464;

    /// Offline request identifier at byte zero.
    const ID: u8 = 0x05;

    /// Validates one complete client `payload` and returns the supported probe.
    ///
    /// # Errors
    ///
    /// Returns [`DecodeError`] for a wrong length, ID, marker, protocol version
    /// or nonzero padding, checked in that order. See the [crate example](crate).
    pub fn decode(payload: &[u8]) -> Result<Self, DecodeError> {
        let [version, padding @ ..] = body::<{ Self::LEN - HEADER_LEN }>(payload, Self::ID)?;
        if *version != PROTOCOL {
            return Err(DecodeError::UnsupportedProtocol);
        }
        if padding.iter().any(|&byte| byte != 0) {
            return Err(DecodeError::NonZeroPadding);
        }
        Ok(Self)
    }

    /// Returns the complete zero-padded probe shown in the [crate example](crate).
    pub fn encode(self) -> [u8; Self::LEN] {
        let mut payload = [0; Self::LEN];
        payload[0] = Self::ID;
        payload[1..HEADER_LEN].copy_from_slice(&MAGIC);
        payload[HEADER_LEN] = PROTOCOL;
        payload
    }
}

/// Opaque server identifier in wire order, as used in the [crate example](crate).
///
/// The transport owns its generation and lifetime. The codec preserves all bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerGuid(
    /// The eight bytes carried in the reply without numeric conversion.
    pub [u8; 8],
);

/// The first offline server reply for the captured zero security flag and MTU.
///
/// See the [crate example](crate) for construction from a server identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenConnectionReply1 {
    /// The server's identifier, repeated in the subsequent offline reply.
    pub server_guid: ServerGuid,
}

/// Encoding and validation of the captured server reply.
impl OpenConnectionReply1 {
    /// Complete UDP payload size in bytes, excluding IPv4 and UDP headers.
    pub const LEN: usize = 28;

    /// Offline reply identifier at byte zero.
    const ID: u8 = 0x06;

    /// Reads one complete server `payload` and returns the reply with its original GUID.
    ///
    /// # Errors
    ///
    /// Returns [`DecodeError`] for a wrong length, ID, marker, security flag
    /// or MTU, checked in that order. See the [crate example](crate).
    pub fn decode(payload: &[u8]) -> Result<Self, DecodeError> {
        let [guid @ .., security, high, low] =
            body::<{ Self::LEN - HEADER_LEN }>(payload, Self::ID)?;
        if *security != 0 {
            return Err(DecodeError::UnsupportedSecurity);
        }
        if [*high, *low] != MTU {
            return Err(DecodeError::UnsupportedMtu);
        }
        Ok(Self {
            server_guid: ServerGuid(*guid),
        })
    }

    /// Returns the complete reply with the supplied GUID in its original byte order.
    ///
    /// The zero security flag precedes the BE MTU. See the [crate example](crate).
    pub fn encode(self) -> [u8; Self::LEN] {
        let mut payload = [0; Self::LEN];
        payload[0] = Self::ID;
        payload[1..HEADER_LEN].copy_from_slice(&MAGIC);
        payload[HEADER_LEN..25].copy_from_slice(&self.server_guid.0);
        payload[26..].copy_from_slice(&MTU);
        payload
    }
}
