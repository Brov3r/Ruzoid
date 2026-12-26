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
    /// Apply one authenticated public map change for the current reset.
    Symbol(
        /// Checked operation with a single receipt for the simulation owner.
        super::replication::symbols::Job,
    ),
    /// Load or update one authenticated viewer's hidden map authors.
    Authors(
        /// World-scoped account operation with one private completion channel.
        super::replication::authors::Job,
    ),
    /// Update one enabled intact pane or its attached curtain.
    Opening(
        /// Checked transition with a private result channel.
        super::replication::windows::openings::Job,
    ),
    /// Change one authoritative unlocked door under a checked revision.
    Door(
        /// Checked transition with a private result channel.
        super::replication::windows::doors::Job,
    ),
    /// Persist one window and its paired glass under the active reset.
    Window(
        /// Checked proposal with a private result channel.
        super::replication::windows::Job,
    ),
    /// Store both inventories with their itemized history.
    Trade(
        /// Immutable proposal and one private result channel.
        super::replication::trading::Job,
    ),
    /// Store an authenticated creation under a world-specific uniqueness constraint.
    Faction(
        /// Validated owner and final name with a private completion channel.
        super::replication::factions::Job,
    ),
    /// Resolve a checked map slot and durably initialize it at most once.
    Explore(
        /// Shared by all sessions waiting for this slot.
        super::replication::items::Explore,
    ),
    /// Atomic inventory and optional floor save with completion notification.
    Inventory(
        /// Checked proposal prepared by the world owner.
        super::replication::items::Job,
    ),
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
    /// One confirmed player's support request and private response channel.
    Tickets(
        /// Owned messages and verified account identity.
        super::tickets::Job,
    ),
    /// One coalesced simulation checkpoint, queued before any returning profile read.
    Positions {
        /// World that owns every entry in this batch.
        reset_id: i32,
        /// Cumulative active real time, including earlier runs.
        elapsed: Duration,
        /// Last validated tile and floor for each changed primary character.
        positions: HashMap<PlayerId, [f32; 3]>,
        /// Absolute survivor clocks for departed characters only.
        survival: HashMap<PlayerId, crate::profiles::Survival>,
        /// Updated vehicle to save atomically with the passengers.
        sedan: Option<crate::vehicles::sedan::Saved>,
    },
    /// One acknowledged world entry, independent of the lifetime of the socket.
    Visit {
        /// Account that received its own player identity.
        player: PlayerId,
        /// Address observed by the UDP listener.
        ip: Ipv4Addr,
    },
}

/// Runs the dedicated account worker until all senders of `jobs` have closed.
///
/// `db` and the password engine are never accessed on the async socket thread.
/// `policy` and the world item `definitions` are fixed for the listener lifetime.
/// Returns true only if every world and character checkpoint succeeded.
pub(super) fn work(
    mut db: Connection,
    policy: Auth,
    mut jobs: mpsc::Receiver<Work>,
    definitions: &protocol::character::Definitions,
) -> bool {
    let mut saved_all = true;
    while let Some(work) = jobs.blocking_recv() {
        let mut job = match work {
            Work::Symbol(request) => {
                request.run(&mut db);
                continue;
            }
            Work::Authors(request) => {
                request.run(&db);
                continue;
            }
            Work::Door(request) => {
                request.run(&mut db);
                continue;
            }
            Work::Opening(request) => {
                request.run(&mut db);
                continue;
            }
            Work::Window(request) => {
                request.run(&mut db);
                continue;
            }
            Work::Trade(request) => {
                request.run(&mut db);
                continue;
            }
            Work::Faction(request) => {
                request.run(&db);
                continue;
            }
            Work::Explore(request) => {
                request.run(&mut db, definitions);
                continue;
            }
            Work::Inventory(request) => {
                request.run(&mut db);
                continue;
            }
            Work::Login(job) => job,
            Work::Profile(request) => {
                request.run(&db);
                continue;
            }
            Work::Tickets(request) => {
                request.run(&mut db);
                continue;
            }
            Work::Positions {
                reset_id,
                positions,
                elapsed,
                survival,
                sedan,
            } => {
                match checkpoint(&mut db, reset_id, elapsed, positions, survival, sedan) {
                    Ok(complete) => saved_all &= complete,
                    Err(error) => {
                        saved_all = false;
                        tracing::error!(%error, reset_id, active_ms = %elapsed.as_millis(), "world checkpoint failed");
                    }
                }
                continue;
            }
            Work::Visit { player, ip } => {
                if let Err(error) = accounts::record_connection(&db, player, ip) {
                    tracing::error!(%error, player_id=player.0, "could not record world entry");
                }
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
    saved_all
}

/// Persists validated `positions` and active `elapsed` time for `reset_id` together on `db`.
///
/// Saves the optional `sedan` pose in the same transaction and departed `survival` clocks after positions. An inconsistent
/// character is reported individually so other players can still save. Returns
/// false if any individual write failed despite a successful commit.
///
/// # Errors
///
/// Propagates transaction errors. A failed commit leaves the batch unconfirmed.
fn checkpoint(
    db: &mut Connection,
    reset_id: i32,
    elapsed: Duration,
    positions: HashMap<PlayerId, [f32; 3]>,
    survival: HashMap<PlayerId, crate::profiles::Survival>,
    sedan: Option<crate::vehicles::sedan::Saved>,
) -> anyhow::Result<bool> {
    let tx = db.transaction()?;
    super::calendar::save(&tx, reset_id, elapsed)?;
    if let Some(car) = sedan {
        car.save(&tx, reset_id)?;
    }
    let mut complete = true;
    let mut saved = 0usize;
    for (player, position) in positions {
        match crate::profiles::save_position(&tx, player, reset_id, position) {
            Ok(()) => saved += 1,
            Err(error) => {
                complete = false;
                tracing::error!(%error, player_id=player.0, "character position not saved")
            }
        }
    }
    for (player, clock) in survival {
        if let Err(error) = clock.save(&tx, player, reset_id) {
            complete = false;
            tracing::error!(%error, player_id=player.0, reset_id, "survival clock not saved");
        }
    }
    tx.commit()?;
    tracing::debug!(saved, "character positions committed");
    Ok(complete)
}

/// Game lifecycle independent of RakNet phase. Removing a peer releases its slot.
#[derive(Default)]
pub(super) enum Admission {
    /// Waiting for one game Login or a standalone status probe.
    #[default]
    Waiting,
    /// Already answered the unauthenticated probe. No game admission is possible.
    Probed,
    /// Slot and canonical name reserved until the worker responds.
    Checking {
        /// Exact spelling, checked by the account worker before promoting the peer.
        username: String,
        /// Lowercase reservation key.
        key: String,
        /// Reserved connection slot, released on failure or peer removal.
        slot: Slot,
        /// Unique reply path for this session.
        result: oneshot::Receiver<Decision>,
    },
    /// Authentication finished. The session owns one world transfer.
    Authorized {
        /// Authenticated spelling for the server-generated ConnectedPlayer reply.
        username: String,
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
    /// Returns a producer for the simulation's ordered position checkpoints.
    pub(super) fn writer(&self) -> mpsc::Sender<Work> {
        self.jobs.clone()
    }

    /// Reserves one database operation before acknowledging a world entry.
    ///
    /// # Errors
    ///
    /// A closed or saturated worker prevents the server from starting the reply.
    pub(super) fn reserve_visit(&self) -> Result<mpsc::OwnedPermit<Work>, SessionError> {
        self.jobs
            .clone()
            .try_reserve_owned()
            .map_err(|_| SessionError::Limit)
    }

    /// Returns a gate using `policy` and the queue to pass to [work].
    pub(super) fn new(policy: Auth) -> (Self, mpsc::Receiver<Work>) {
        // A live slot can have one outstanding login or profile operation.
        // A complete wave must fit even while the worker is hashing a password.
        let (jobs, receiver) = mpsc::channel(policy.max_players);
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
        Ok(Admission::Checking {
            username: login.username.to_owned(),
            key,
            slot,
            result,
        })
    }
}

/// Game transition actions on the transport owner.
impl Peer {
    /// Answers one pre-login status probe using the confirmed transport count.
    ///
    /// The address in `body` is opaque. The count `connected` includes this
    /// peer and `capacity` is the configured maximum number of players.
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, excessive address lengths, impossible counters
    /// or a failed transport send. No address enters logs or account storage.
    pub(super) fn answer_probe(
        &mut self,
        body: &[u8],
        connected: usize,
        capacity: usize,
    ) -> Result<Vec<Vec<u8>>, SessionError> {
        use protocol::reference::{self, Direction, Value};
        if !matches!(self.admission, Admission::Waiting)
            || !matches!(body, [0x86, 0, 116, ..])
            || body.len() > 260
        {
            return Err(SessionError::Unexpected);
        }
        let fields =
            reference::decode(body, Direction::Client).map_err(|_| SessionError::Mismatch)?;
        let [Value::Utf(label)] = fields.as_slice() else {
            return Err(SessionError::Mismatch);
        };
        if label.is_empty() || label.chars().any(char::is_control) {
            return Err(SessionError::Mismatch);
        }
        let count = i32::try_from(connected).map_err(|_| SessionError::Limit)?;
        let limit = i32::try_from(capacity).map_err(|_| SessionError::Limit)?;
        let response = reference::encode(
            116,
            Direction::Server,
            &[Value::Utf(label), Value::I32(count), Value::I32(limit)],
        )
        .map_err(|_| SessionError::Mismatch)?;
        self.admission = Admission::Probed;
        self.session.send_with(&response, Mode::Unreliable, None)
    }

    /// Sends `reason` once and reserves a bounded interval for delivery feedback.
    ///
    /// # Errors
    ///
    /// Invalid local reason text or exhausted transport credit invalidates this peer.
    pub(super) fn deny(&mut self, reason: Reject) -> Result<Vec<Vec<u8>>, SessionError> {
        let body = reason.encode().map_err(|_| SessionError::Unexpected)?;
        self.admission = Admission::Refusing(Instant::now() + Duration::from_millis(1500));
        // The public ban explanation and arbitrary client text stay out of logs.
        let safe = match &reason {
            Reject::BannedReason(_) => &Reject::Banned,
            other => other,
        };
        tracing::debug!(reason = ?safe, elapsed_ms = self.started.elapsed().as_millis(), "login refused");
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
            Admission::Probed => {
                if now >= self.login_deadline {
                    return self.session.kick();
                }
            }
            _ if now >= self.login_deadline => {
                tracing::debug!(stage = self.progress(), "login deadline expired");
                return self.deny(Reject::Denied);
            }
            Admission::Checking {
                username,
                key,
                slot,
                result,
            } => match result.try_recv() {
                Ok(Ok(grant)) => {
                    tracing::info!(
                        player_id = grant.player.0,
                        username = ?username,
                        slot = slot.0,
                        registered = grant.registered,
                        elapsed_ms = self.started.elapsed().as_millis(),
                        rtt_ms = self.session.rtt().or(self.confirmation_rtt).map(|d| d.as_millis()),
                        "player authenticated"
                    );
                    self.admission = Admission::Authorized {
                        username: std::mem::take(username),
                        key: std::mem::take(key),
                        player: grant.player,
                        transfer: Transfer::new(*slot),
                    };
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
