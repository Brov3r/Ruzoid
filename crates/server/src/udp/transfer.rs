//! Per-connection progress through shared reliable world messages.
use crate::bootstrap::Bootstrap;
use net::{Session, SessionError};
use protocol::{login::ClientMessage, world::Slot};

/// Cursor for an authenticated player. The slot is reserved until disconnect.
pub(super) struct Transfer {
    /// Connection slot reserved during account verification.
    pub(super) slot: Slot,
    /// Next spawn table, followed by the next RequestData part.
    next: usize,
    /// All details have been submitted to the reliable sender.
    sent: bool,
    /// Profile loading and observer state allocated only for authenticated peers.
    pub(super) join: Box<super::join::Join>,
}

/// Bounded send and receive transitions for one world admission.
impl Transfer {
    /// Creates a fresh cursor for `slot` without copying world data.
    pub(super) fn new(slot: Slot) -> Self {
        Self {
            slot,
            next: 0,
            sent: false,
            join: Box::default(),
        }
    }

    /// Reports which part of world setup is active when a connection ends.
    pub(super) fn progress(&self) -> &'static str {
        if self.sent {
            self.join.progress()
        } else {
            "world_details"
        }
    }

    /// Appends one region or up to twelve details parts from `world` to `out`.
    ///
    /// The transport `session` owns retransmissions. Wait for region ACKs
    /// before starting unordered details so a late fragment cannot leave a
    /// client with an incomplete spawn menu.
    ///
    /// # Errors
    ///
    /// Propagates an invalid cursor or permanent transport failure. A full
    /// window leaves the unsent message at the head of the next timer pass.
    pub(super) fn poll(
        &mut self,
        world: &Bootstrap,
        session: &mut Session,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<(), SessionError> {
        if self.sent {
            return Ok(());
        }
        let start = world.regions.len();
        if self.next == start && session.pending_count() != 0 {
            return Ok(());
        }
        for _ in 0..12 {
            if session.pending_count() >= 48 {
                break;
            }
            let part;
            let body = if let Some(region) = world.regions.get(self.next) {
                region.as_slice()
            } else {
                part = world
                    .details
                    .part(self.next - start, self.slot)
                    .map_err(|_| SessionError::Unexpected)?;
                &part
            };
            match session.send(body, None) {
                Ok(packets) => out.extend(packets),
                Err(SessionError::Limit) if session.pending_count() != 0 => break,
                Err(error) => return Err(error),
            }
            self.next += 1;
            if self.next <= start {
                break;
            }
            if self.next == start + world.details.count() {
                self.sent = true;
                tracing::debug!(slot = self.slot.0, "world details submitted");
                break;
            }
        }
        Ok(())
    }

    /// Consumes the short client signal or subsequent game input in `body`.
    ///
    /// The signal has no known flow-control meaning.
    ///
    /// # Errors
    ///
    /// Rejects premature, malformed or unsupported messages for this peer.
    pub(super) fn receive(&mut self, body: &[u8]) -> Result<(), SessionError> {
        if !self.sent {
            return Err(SessionError::Unexpected);
        }
        if ClientMessage::decode(body) == Ok(ClientMessage::DetailsSignal) {
            return Ok(());
        }
        self.join.receive(body)
    }
}
