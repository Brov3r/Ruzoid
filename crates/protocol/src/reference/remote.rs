//! Native receive-buffer notifications read by the Build 42.23.0 Java binding.
//!
//! These local events have no established UDP encoding. Keep this parser
//! separate from the RakNet session and from the game envelope decoder.

use super::Error;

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

/// Decoding at the native receive-buffer boundary only.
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
}
