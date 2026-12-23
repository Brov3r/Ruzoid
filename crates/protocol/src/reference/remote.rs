//! Native receive-buffer notifications read by the Build 42.23.0 Java binding.
//!
//! These local events have no established UDP encoding. Keep this parser
//! separate from the RakNet session and from the game envelope decoder.
//!
//! # Examples
//!
//! Inspect a synthetic notification and change its local index in place.
//!
//! ```
//! use protocol::reference::remote::{ClientEffect, RemoteNotice};
//! let mut buffer = [0x20, 7, 0xab];
//! let (notice, suffix) = RemoteNotice::read(&buffer)?;
//! assert_eq!(notice.client_effect(), ClientEffect::QueueConnectionLost);
//! assert_eq!(suffix, &[0xab]);
//! RemoteNotice::Lost(3).write_prefix(&mut buffer)?;
//! assert_eq!(buffer, [0x20, 3, 0xab]);
//! # Ok::<(), protocol::reference::Error>(())
//! ```

use super::Error;

/// Stock client handling after the native notification reaches the binding.
///
/// See the [module example](crate::reference::remote). Neither case authorizes
/// a transport to change a connection or to send a reply.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClientEffect {
    /// Record the diagnostic without a deferred client event.
    LogOnly,
    /// Log the loss and queue a connection-lost message for `OnConnectFailed`.
    QueueConnectionLost,
}

/// A remote peer notification with a local connection index.
/// See [`Self::read`] for a prefix example.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RemoteNotice {
    /// The binding reports that a remote connection ended.
    Disconnected(
        /// Index in the local connection array.
        u8,
    ),
    /// The binding reports a remote loss and queues a client disconnect notice.
    Lost(
        /// Index in the local connection array.
        u8,
    ),
    /// The binding reports a remote peer joining.
    Joined(
        /// Index in the local connection array.
        u8,
    ),
}

/// Offline inspection and editing of the native receive-buffer prefix.
impl RemoteNotice {
    /// Reads the consumed prefix of `buffer` and returns the event and untouched suffix.
    ///
    /// The binding does not establish a total event length. The caller must
    /// retain the original record boundary and treat the suffix as unknown.
    ///
    /// # Errors
    ///
    /// Rejects missing ID or index bytes and unrelated event identifiers.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::reference::remote::RemoteNotice;
    /// let (event, rest) = RemoteNotice::read(&[0x21, 7])?;
    /// assert_eq!(event, RemoteNotice::Joined(7));
    /// assert!(rest.is_empty());
    /// # Ok::<(), protocol::reference::Error>(())
    /// ```
    pub fn read(buffer: &[u8]) -> Result<(Self, &[u8]), Error> {
        let [kind, index, rest @ ..] = buffer else {
            return Err(Error::Length);
        };
        let event = match *kind {
            0x1f => Self::Disconnected(*index),
            0x20 => Self::Lost(*index),
            0x21 => Self::Joined(*index),
            _ => return Err(Error::Unsupported),
        };
        Ok((event, rest))
    }

    /// Writes the notification ID and unsigned local index into `buffer`.
    ///
    /// Only the first two bytes change. Any opaque suffix stays in place.
    /// This operation allocates nothing and establishes no network layout.
    /// See the [module example](crate::reference::remote).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Length`] without modifying a buffer shorter than two bytes.
    pub fn write_prefix(self, buffer: &mut [u8]) -> Result<(), Error> {
        let prefix = buffer.first_chunk_mut::<2>().ok_or(Error::Length)?;
        *prefix = match self {
            Self::Disconnected(index) => [0x1f, index],
            Self::Lost(index) => [0x20, index],
            Self::Joined(index) => [0x21, index],
        };
        Ok(())
    }

    /// Describes the client's reaction without executing it.
    ///
    /// Only remote loss queues a client failure. The server binding logs all
    /// three notifications. See the [module example](crate::reference::remote).
    pub const fn client_effect(self) -> ClientEffect {
        match self {
            Self::Disconnected(_) | Self::Joined(_) => ClientEffect::LogOnly,
            Self::Lost(_) => ClientEffect::QueueConnectionLost,
        }
    }
}
