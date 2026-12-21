//! Game admission state held by the UDP owner, with one bounded blocking worker.
use super::{Peer, transfer::Transfer};
use crate::{
    accounts::{self, Grant, PlayerId},
    settings::Auth,
};
use net::{Mode, Phase, ReceiptId, SessionError};
use protocol::login::{AccessDenied as Reject, Login, VERSION};
use protocol::world::Slot;
use rusqlite::Connection;
use std::{collections::HashMap, net::Ipv4Addr, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    time::Instant,
};

/// Identifier reserved for the single denial sent on this connection.
const DENIAL: ReceiptId = ReceiptId(0);

/// Exactly one account decision or protocol denial.
type Decision = Result<Grant, Reject>;

/// Work item with no debug representation. The reply is scoped to one session.
pub(super) struct Job {
    /// Validated account spelling.
    name: String,
    /// Reusable credential, never logged.
    secret: Vec<u8>,
    /// Source for registration limits.
    ip: Ipv4Addr,
    /// Latest permitted decision time.
    deadline: Instant,
    /// Dropped receiver signals a cancelled connection.
    reply: oneshot::Sender<Decision>,
}

/// Bounded serial work for a single SQLite owner.
pub(super) enum Work {
    /// Password admission and possible registration.
    Login(
        /// Private login fields.
        Job,
    ),
    /// Primary character lookup or creation.
    Profile(
        /// Session-specific operation.
        crate::profiles::Job,
    ),
}

/// Runs the dedicated account worker until all senders of `jobs` have closed.
///
/// `db` and the password engine are never accessed on the async socket thread.
/// `policy` is fixed for the lifetime of the listener.
pub(super) fn work(mut db: Connection, policy: Auth, mut jobs: mpsc::Receiver<Work>) {
    while let Some(work) = jobs.blocking_recv() {
        let mut job = match work {
            Work::Login(job) => job,
            Work::Profile(request) => {
                request.run(&db);
                continue;
            }
        };
        let cancelled = || job.reply.is_closed() || Instant::now() >= job.deadline;
        if cancelled() {
            continue;
        }
        let result =
            accounts::authenticate(&mut db, policy, job.ip, &job.name, &job.secret, cancelled);
        job.secret.fill(0);
        let decision = match result {
            Ok(decision) => decision,
            Err(error) => {
                tracing::error!(%error,"account verification unavailable");
                Err(Reject::Denied)
            }
        };
        if job.reply.send(decision).is_err() {
            tracing::debug!("session ended before login result");
        }
    }
}

/// Game lifecycle independent of RakNet phase. Removing a peer releases its slot.
#[derive(Default)]
pub(super) enum Admission {
    /// Waiting for one game Login.
    #[default]
    Waiting,
    /// Slot and canonical name reserved until the worker responds.
    Checking {
        /// Lowercase reservation key.
        key: String,
        /// Reserved connection slot, released on failure or peer removal.
        slot: Slot,
        /// Unique reply path for this session.
        result: oneshot::Receiver<Decision>,
    },
    /// Authentication finished. The session owns one world transfer.
    Authorized {
        /// Lowercase name retained for duplicate checks.
        key: String,
        /// Stable account identity for the next game phase.
        player: PlayerId,
        /// World setup progress and the reserved connection slot.
        transfer: Transfer,
    },
    /// Waiting for an ACK on the denial before disconnecting.
    Refusing(
        /// Latest time at which to send the disconnect.
        Instant,
    ),
}

/// Bounded admission queue and per-address attempt counters.
pub(super) struct Gate {
    /// Immutable account policy.
    policy: Auth,
    /// Nonblocking producer for the only database worker.
    jobs: mpsc::Sender<Work>,
    /// Source address to expiry and attempts in the current minute.
    attempts: HashMap<Ipv4Addr, (Instant, u32)>,
}

/// Admission checks performed before starting expensive work.
impl Gate {
    /// Returns a gate using `policy` and the queue to pass to [work].
    pub(super) fn new(policy: Auth) -> (Self, mpsc::Receiver<Work>) {
        let (jobs, receiver) = mpsc::channel(16);
        (
            Self {
                policy,
                jobs,
                attempts: HashMap::new(),
            },
            receiver,
        )
    }

    /// Queues a profile `job` without waiting for SQLite.
    ///
    /// # Errors
    ///
    /// Reports exhaustion or shutdown of the bounded worker.
    pub(super) fn profile(&self, job: crate::profiles::Job) -> Result<(), SessionError> {
        self.jobs
            .try_send(Work::Profile(job))
            .map_err(|_| SessionError::Limit)
    }

    /// Records one attempt from `ip` at `now` without allowing unbounded source growth.
    ///
    /// # Errors
    ///
    /// Returns a busy refusal on rate or memory exhaustion.
    fn permit(&mut self, ip: Ipv4Addr, now: Instant) -> Result<(), Reject> {
        if self.attempts.len() >= 1024 && !self.attempts.contains_key(&ip) {
            self.attempts.retain(|_, (end, _)| now < *end);
            if self.attempts.len() >= 1024 {
                return Err(Reject::Busy);
            }
        }
        let entry = self.attempts.entry(ip).or_insert((now, 0));
        if now >= entry.0 {
            *entry = (now + Duration::from_secs(60), 0);
        }
        if entry.1 >= self.policy.attempts_per_minute {
            return Err(Reject::Busy);
        }
        entry.1 += 1;
        Ok(())
    }

    /// Checks `body` for `peer` at `ip` against all current `peers` and reserves a slot.
    ///
    /// # Errors
    ///
    /// Rejects invalid fields, stale requests, excessive latency, duplicate names,
    /// exhausted capacity or a full worker queue before committing any account.
    pub(super) fn start<'a>(
        &mut self,
        peer: &Peer,
        ip: Ipv4Addr,
        body: &[u8],
        peers: impl Iterator<Item = &'a Peer>,
    ) -> Result<Admission, Reject> {
        let now = Instant::now();
        self.permit(ip, now)?;
        let deadline = peer.login_deadline;
        if now >= deadline {
            return Err(Reject::Denied);
        }
        let login = Login::decode(body).map_err(|_| Reject::Denied)?;
        if login.version != VERSION {
            if login.version.len() > 32
                || login.version.is_empty()
                || !login
                    .version
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
            {
                return Err(Reject::Denied);
            }
            return Err(Reject::Version(login.version.to_owned()));
        }
        if login.method != 1 {
            return Err(Reject::WrongAuthenticationMethod);
        }
        accounts::validate_name(login.username, self.policy.allow_non_ascii)?;
        if login.credential.is_empty() {
            return Err(Reject::UserPasswordRequired);
        }
        let Some(suffix) = login
            .credential
            .strip_prefix("$2a$12$O/BFHoDFPrfFaNPAACmWpu")
        else {
            return Err(Reject::InvalidUsernamePassword);
        };
        if suffix.len() != 31
            || !suffix
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'/')
        {
            return Err(Reject::InvalidUsernamePassword);
        }
        let key = login.username.to_lowercase();
        let mut occupied = 0u128;
        for other in peers {
            if other.session.phase() == Phase::Connected
                && let Admission::Checking {
                    key: held, slot, ..
                }
                | Admission::Authorized {
                    key: held,
                    transfer: Transfer { slot, .. },
                    ..
                } = &other.admission
            {
                if *held == key {
                    return Err(Reject::AlreadyConnected);
                }
                occupied |= 1u128 << slot.0;
            }
        }
        let slot = Slot(u8::try_from(occupied.trailing_ones()).map_err(|_| Reject::ServerFull)?);
        if usize::from(slot.0) >= self.policy.max_players || slot.0 >= 128 {
            return Err(Reject::ServerFull);
        }
        if self.policy.ping_limit_ms > 0
            && peer
                .session
                .rtt()
                .or(peer.confirmation_rtt)
                .is_some_and(|rtt| {
                    rtt > Duration::from_millis(u64::from(self.policy.ping_limit_ms))
                })
        {
            return Err(Reject::Ping);
        }
        let (reply, result) = oneshot::channel();
        let job = Job {
            name: login.username.to_owned(),
            secret: login.credential.as_bytes().to_vec(),
            ip,
            deadline,
            reply,
        };
        self.jobs
            .try_send(Work::Login(job))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Reject::Busy,
                mpsc::error::TrySendError::Closed(_) => Reject::Denied,
            })?;
        Ok(Admission::Checking { key, slot, result })
    }
}

/// Game transition actions on the transport owner.
impl Peer {
    /// Sends `reason` once and reserves a bounded interval for delivery feedback.
    ///
    /// # Errors
    ///
    /// Invalid local reason text or exhausted transport credit invalidates this peer.
    pub(super) fn deny(&mut self, reason: Reject) -> Result<Vec<Vec<u8>>, SessionError> {
        let body = reason.encode().map_err(|_| SessionError::Unexpected)?;
        self.admission = Admission::Refusing(Instant::now() + Duration::from_millis(1500));
        match &reason {
            Reject::BannedReason(_) => tracing::debug!("login refused by account ban"),
            Reject::Version(_) => tracing::debug!("login refused for game version"),
            other => tracing::debug!(reason=?other,"login refused"),
        }
        self.session.send_with(&body, Mode::Reliable, Some(DENIAL))
    }

    /// Advances login deadlines, consumes at most one worker result and returns due replies.
    ///
    /// # Errors
    ///
    /// Transport errors close only this peer. A missing worker result fails closed.
    pub(super) fn poll_login(&mut self) -> Result<Vec<Vec<u8>>, SessionError> {
        if self.session.phase() != Phase::Connected {
            return Ok(Vec::new());
        }
        let now = Instant::now();
        match &mut self.admission {
            Admission::Refusing(deadline) => {
                if now >= *deadline
                    || self
                        .session
                        .take_receipts()
                        .iter()
                        .any(|r| r.id == DENIAL && r.delivered)
                {
                    return self.session.kick();
                }
            }
            Admission::Authorized { .. } => {}
            _ if now >= self.login_deadline => return self.deny(Reject::Denied),
            Admission::Checking { key, slot, result } => match result.try_recv() {
                Ok(Ok(grant)) => {
                    self.admission = Admission::Authorized {
                        key: std::mem::take(key),
                        player: grant.player,
                        transfer: Transfer::new(*slot),
                    };
                    tracing::info!(
                        player_id = grant.player.0,
                        registered = grant.registered,
                        "player authenticated"
                    );
                }
                Ok(Err(reason)) => return self.deny(reason),
                Err(oneshot::error::TryRecvError::Closed) => return self.deny(Reject::Denied),
                Err(oneshot::error::TryRecvError::Empty) => {}
            },
            Admission::Waiting => {}
        }
        Ok(Vec::new())
    }

    /// Returns the admitted player identifier, if world setup is permitted.
    pub(super) fn player(&self) -> Option<PlayerId> {
        if let Admission::Authorized { player, .. } = self.admission {
            Some(player)
        } else {
            None
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/udp/auth.rs"]
mod tests;
