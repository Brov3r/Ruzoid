//! Private support requests tied to one acknowledged player session.
//!
//! The UDP owner only buffers validated input and delivers encoded replies.
//! The existing SQLite worker owns the transaction and the account lookup.

use super::{
    auth::{Gate, Work},
    entry::Entry,
};
use crate::accounts::{self, PlayerId};
use net::{Session, SessionError};
use protocol::social::Request;
use rusqlite::Connection;
use std::time::Duration;
use tokio::{
    sync::{mpsc, oneshot},
    time::Instant,
};

/// At most 8 KiB of new message text may wait behind a worker operation.
const BATCH_LIMIT: usize = 4;

/// Minimum interval between two worker submissions from the same session.
const INTERVAL: Duration = Duration::from_secs(1);

/// One bounded batch. Neither the messages nor the reply may enter logs.
pub(super) struct Job {
    /// Stable account key from the authenticated session.
    player: PlayerId,
    /// Distinct messages in arrival order, empty for a refresh.
    messages: Vec<String>,
    /// Private result channel dropped on disconnect.
    reply: oneshot::Sender<Vec<u8>>,
}

/// Blocking persistence performed exclusively by the admission worker.
impl Job {
    /// Saves accepted submissions on `db` even if their session has closed.
    ///
    /// Skips abandoned reads. Storage failures close the reply channel.
    /// Diagnostics omit SQLite error details, which may contain private data.
    pub(super) fn run(self, db: &mut Connection) {
        if self.messages.is_empty() && self.reply.is_closed() {
            return;
        }
        match accounts::ticket_list(db, self.player, &self.messages) {
            Ok(body) => {
                if self.reply.send(body).is_err() {
                    tracing::debug!("session ended before ticket delivery");
                }
            }
            Err(_) => tracing::error!("private ticket operation failed"),
        }
    }
}

/// One snapshot in progress per session, including transport backpressure.
#[derive(Default)]
enum Pending {
    /// The next batch may be submitted once its rate limit permits.
    #[default]
    Idle,
    /// The worker has accepted the current batch.
    Reading(
        /// Snapshot addressed only to this session.
        oneshot::Receiver<Vec<u8>>,
    ),
    /// The committed snapshot is waiting for reliable send credit.
    Sending(
        /// Complete ViewTickets envelope.
        Vec<u8>,
    ),
}

/// Per-session queue for private ticket operations after world admission.
#[derive(Default)]
pub(super) struct Tickets {
    /// New tickets coalesced by exact text before worker submission.
    messages: Vec<String>,
    /// One response covers every waiting list request or submission.
    refresh: bool,
    /// Earliest next submission, absent until the first worker operation.
    next: Option<Instant>,
    /// Outstanding worker reply or transport backlog.
    pending: Pending,
}

/// Nonblocking request collection and private response delivery.
impl Tickets {
    /// Accepts a ticket `body` only after `entry` confirms player delivery.
    ///
    /// Ignores premature or excessive submissions. Neither the claimed author
    /// nor a requested account filter is retained.
    ///
    /// # Errors
    ///
    /// Rejects malformed or unrelated envelopes from a confirmed session.
    pub(super) fn receive(&mut self, entry: &Entry, body: &[u8]) -> Result<(), SessionError> {
        if !matches!(entry, Entry::InWorld { visit: None, .. }) {
            tracing::trace!("ignored ticket request before admission");
            return Ok(());
        }
        match Request::decode(body, |_| None).map_err(|_| SessionError::Unexpected)? {
            Request::ViewTickets { .. } => {}
            Request::AddTicket { text, .. } => {
                if self.messages.len() >= BATCH_LIMIT {
                    tracing::trace!("ignored excessive ticket submission");
                    return Ok(());
                }
                if !self.messages.iter().any(|message| message == text) {
                    self.messages.push(text.to_owned());
                }
            }
            _ => return Err(SessionError::Unexpected),
        }
        self.refresh = true;
        Ok(())
    }

    /// Queues a batch via `gate` for the authenticated `player` if due.
    ///
    /// A saturated database queue leaves all messages available for retry.
    ///
    /// # Errors
    ///
    /// Reports shutdown of the SQLite worker.
    fn submit(&mut self, gate: &Gate, player: PlayerId) -> Result<(), SessionError> {
        let now = Instant::now();
        if self.next.is_some_and(|next| next > now) {
            return Ok(());
        }
        let permit = match gate.writer().try_reserve_owned() {
            Ok(permit) => permit,
            Err(mpsc::error::TrySendError::Full(_)) => return Ok(()),
            Err(mpsc::error::TrySendError::Closed(_)) => return Err(SessionError::Unexpected),
        };
        let (reply, result) = oneshot::channel();
        permit.send(Work::Tickets(Job {
            player,
            messages: std::mem::take(&mut self.messages),
            reply,
        }));
        self.refresh = false;
        self.next = Some(now + INTERVAL);
        self.pending = Pending::Reading(result);
        Ok(())
    }

    /// Advances one operation for `player` via `gate` without waiting on I/O.
    ///
    /// Appends reliable unordered replies for `session` to `out` and retries
    /// temporary send-window exhaustion on the next timer pass.
    ///
    /// # Errors
    ///
    /// Propagates worker shutdown, database failure or permanent send errors.
    pub(super) fn poll(
        &mut self,
        gate: &Gate,
        player: PlayerId,
        session: &mut Session,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<(), SessionError> {
        if let Pending::Reading(result) = &mut self.pending {
            match result.try_recv() {
                Ok(body) => self.pending = Pending::Sending(body),
                Err(oneshot::error::TryRecvError::Empty) => return Ok(()),
                Err(oneshot::error::TryRecvError::Closed) => return Err(SessionError::Unexpected),
            }
        }
        if let Pending::Sending(body) = &self.pending {
            match session.send(body, None) {
                Ok(packets) => out.extend(packets),
                Err(SessionError::Limit) if session.pending_count() != 0 => return Ok(()),
                Err(error) => return Err(error),
            }
            self.pending = Pending::Idle;
        }
        if self.refresh {
            self.submit(gate, player)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/udp/tickets.rs"]
mod tests;
