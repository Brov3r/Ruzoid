//! Connected message bodies after reassembly and removal of record headers.

use super::{
    ClientGuid, WireError,
    wire::{endpoint, finish, put_endpoint, take},
};
use std::net::{Ipv4Addr, SocketAddrV4};

/// The ten address slots in [`Control::Accepted`] and [`Control::Incoming`].
pub type AddressList = [SocketAddrV4; 10];

/// Server-assigned transport slot in [`Control::Accepted`].
///
/// The server may reuse the index after the peer disconnects. Its lifetime
/// is independent of persistent game accounts and character slots.
///
/// # Examples
///
/// ```
/// use protocol::raknet::SystemIndex;
/// let second = SystemIndex(1);
/// assert_eq!(second.0.to_be_bytes(), [0, 1]);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct SystemIndex(
    /// Zero-based index encoded as a big-endian word after the client endpoint.
    pub u16,
);

/// A complete transport control body. Time fields retain their original byte order.
///
/// # Examples
///
/// ```
/// use protocol::raknet::{Control, WireError};
/// let bytes = [0, 1, 2, 3, 4, 5, 6, 7, 8];
/// let Control::Ping(time) = Control::decode(&bytes)? else { unreachable!() };
/// let pong = Control::Pong { echo: time, time: [9; 8] }.encode();
/// assert_eq!(&pong[1..9], &bytes[1..]);
/// # Ok::<(), WireError>(())
/// ```
#[derive(Clone, PartialEq, Eq)]
pub enum Control {
    /// Connected latency probe.
    Ping(
        /// Token echoed by the responder.
        [u8; 8],
    ),
    /// Response to a connected ping.
    Pong {
        /// Original ping token.
        echo: [u8; 8],
        /// Responder's time bytes.
        time: [u8; 8],
    },
    /// Security-disabled connection request.
    Request {
        /// Same identifier as in the second offline probe.
        client: ClientGuid,
        /// Bytes to echo on acceptance.
        time: [u8; 8],
    },
    /// Connection request carrying a nonempty transport password.
    PasswordRequest {
        /// Client identifier repeated from Request 2.
        client: ClientGuid,
        /// Request time echoed on acceptance.
        time: [u8; 8],
        /// Secret bytes after the security flag. Never log this field.
        password: Vec<u8>,
    },
    /// Nine-bit rejection stored in two bytes in a reliable record.
    InvalidPassword,
    /// Server acceptance of a transport connection.
    Accepted {
        /// Client endpoint observed by the server.
        client: SocketAddrV4,
        /// Server's index for this transport connection.
        index: SystemIndex,
        /// Server address slots in wire order.
        addresses: AddressList,
        /// Request time.
        echo: [u8; 8],
        /// Server time echoed by the next message.
        time: [u8; 8],
    },
    /// Client confirmation of acceptance.
    Incoming {
        /// Server endpoint observed by the client.
        server: SocketAddrV4,
        /// Client address slots in wire order.
        addresses: AddressList,
        /// Acceptance time.
        echo: [u8; 8],
        /// Client time.
        time: [u8; 8],
    },
    /// End of a connected session.
    Disconnect,
    /// Voice connection request.
    VoiceRequest(
        /// Opaque request bytes.
        [u8; 4],
    ),
    /// Voice connection response.
    VoiceReply(
        /// Server voice settings in wire order. See [`Control::VOICE_DISABLED`].
        [u8; 32],
    ),
    /// Closes the voice channel while preserving the transport connection.
    VoiceClose,
}

/// Reads all address slots from `input` in order.
///
/// # Errors
///
/// Stops at the first incomplete or unsupported endpoint.
fn slots(input: &mut &[u8]) -> Result<AddressList, WireError> {
    let mut list = [SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0); 10];
    for slot in &mut list {
        *slot = endpoint(input)?;
    }
    Ok(list)
}

/// Conversion at the control body boundary, including the inner ID.
impl Control {
    /// Responds to [`Self::VoiceRequest`] with the Build 42.23.0 disabled voice settings.
    ///
    /// Send this body reliably in order on channel zero. All eight words use
    /// the native server's big-endian representation.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::raknet::Control;
    /// let reply = Control::VOICE_DISABLED.encode();
    /// assert_eq!(&reply[..5], &[0x2d, 0, 0, 0, 0]);
    /// ```
    pub const VOICE_DISABLED: Self = Self::VoiceReply([
        0, 0, 0, 0, // Voice disabled.
        0, 0, 0x5d, 0xc0, // Sample rate 24000.
        0, 0, 0, 20, // Period.
        0, 0, 0, 5, // Complexity.
        0, 0, 0x1f, 0x40, // Buffering 8000.
        0x41, 0x20, 0, 0, // Minimum distance 10.0.
        0x42, 0xc8, 0, 0, // Maximum distance 100.0.
        0, 0, 0, 1, // 3D voice.
    ]);

    /// Parses one complete `body` as in the [control example](Self).
    ///
    /// # Errors
    ///
    /// Rejects unknown IDs, game envelopes, short or trailing bytes, unsupported
    /// address families and nonzero fields outside the captured profile.
    pub fn decode(body: &[u8]) -> Result<Self, WireError> {
        let mut input = body;
        let [id] = take(&mut input)?;
        let value = match id {
            0 => Self::Ping(take(&mut input)?),
            3 => Self::Pong {
                echo: take(&mut input)?,
                time: take(&mut input)?,
            },
            9 => {
                let client = ClientGuid(take(&mut input)?);
                let time = take(&mut input)?;
                if take(&mut input)? != [0] {
                    return Err(WireError::UnsupportedSecurity);
                }
                if input.is_empty() {
                    Self::Request { client, time }
                } else {
                    if input.len() > 255 || !input.iter().all(|b| matches!(b, 32..=126)) {
                        return Err(WireError::ControlLayout);
                    }
                    return Ok(Self::PasswordRequest {
                        client,
                        time,
                        password: input.to_vec(),
                    });
                }
            }
            0x10 => Self::Accepted {
                client: endpoint(&mut input)?,
                index: SystemIndex(u16::from_be_bytes(take(&mut input)?)),
                addresses: slots(&mut input)?,
                echo: take(&mut input)?,
                time: take(&mut input)?,
            },
            0x13 => Self::Incoming {
                server: endpoint(&mut input)?,
                addresses: slots(&mut input)?,
                echo: take(&mut input)?,
                time: take(&mut input)?,
            },
            0x18 if take(&mut input)? == [8] => Self::InvalidPassword,
            0x15 => Self::Disconnect,
            0x2c => Self::VoiceRequest(take(&mut input)?),
            0x2d => Self::VoiceReply(take(&mut input)?),
            0x2e => Self::VoiceClose,
            _ => return Err(WireError::UnexpectedId),
        };
        finish(input)?;
        Ok(value)
    }

    /// Returns the complete [control body](Self) ready for a [`super::Record`].
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::Ping(time) => {
                out.push(0);
                out.extend(time);
            }
            Self::Pong { echo, time } => {
                out.push(3);
                out.extend(echo);
                out.extend(time);
            }
            Self::InvalidPassword => out.extend([0x18, 8]),
            Self::PasswordRequest {
                client,
                time,
                password,
            } => {
                out = Self::Request {
                    client: *client,
                    time: *time,
                }
                .encode();
                out.extend(password);
            }
            Self::Request { client, time } => {
                out.push(9);
                out.extend(client.0);
                out.extend(time);
                out.push(0);
            }
            Self::Accepted {
                client,
                addresses,
                echo,
                time,
                ..
            }
            | Self::Incoming {
                server: client,
                addresses,
                echo,
                time,
            } => {
                let accepted = matches!(self, Self::Accepted { .. });
                out.push(if accepted { 0x10 } else { 0x13 });
                put_endpoint(&mut out, *client);
                if let Self::Accepted { index, .. } = self {
                    out.extend(index.0.to_be_bytes());
                }
                for addr in addresses {
                    put_endpoint(&mut out, *addr);
                }
                out.extend(echo);
                out.extend(time);
            }
            Self::Disconnect => out.push(0x15),
            Self::VoiceRequest(bytes) => {
                out.push(0x2c);
                out.extend(bytes);
            }
            Self::VoiceReply(bytes) => {
                out.push(0x2d);
                out.extend(bytes);
            }
            Self::VoiceClose => out.push(0x2e),
        }
        out
    }
}
