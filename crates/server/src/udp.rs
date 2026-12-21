//! Single-owner IPv4 socket loop. Each endpoint has independent transport state.
mod auth;
mod join;
mod transfer;
use crate::bootstrap::{Bootstrap, Prepared};

use crate::settings::Settings;
use anyhow::{Context, ensure};
use auth::{Admission, Gate};
use net::{Phase, Session, SessionError};
use protocol::{
    login::{AccessDenied, VERSION},
    raknet::{Datagram, Refusal, ServerGuid, WireError},
};
use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    time::Duration,
};
use tokio::{
    net::UdpSocket,
    time::{Instant, MissedTickBehavior},
};

/// One endpoint with transport and game admission state.
struct Peer {
    /// Time origin for the session's monotonic clock.
    started: Instant,
    /// Transport state, independent of all other peers.
    session: Session,
    /// Game account status for this specific session.
    admission: Admission,
    /// Start of the acceptance round trip, before the first ACK sample is available.
    accepted_at: Option<Instant>,
    /// Measured time from acceptance to the matching client confirmation.
    confirmation_rtt: Option<Duration>,
    /// Latest permitted time for the account decision.
    login_deadline: Instant,
    /// Diagnostic context containing only a local connection number.
    span: tracing::Span,
}

/// UDP listener state. The event loop is the only writer.
struct Listener {
    /// Validated limits and admission policy.
    settings: Settings,
    /// Concrete advertised IPv4 endpoint.
    local: SocketAddrV4,
    /// Server identity stable for this process.
    guid: ServerGuid,
    /// Precomputed transport password or empty bytes.
    secret: Vec<u8>,
    /// Active and pending sessions indexed by source endpoint.
    peers: HashMap<SocketAddrV4, Peer>,
    /// Internal memory budget for unauthenticated handshakes only.
    pending_budget: usize,
    /// Rate-limited account admission.
    gate: Gate,
    /// Next process-local connection number.
    next: u64,
    /// Earliest allowed client-triggered warning across this listener.
    warn_after: Instant,
    /// Remaining stateless response budget for the current second.
    available: u16,
    /// Time of next admission budget refill.
    refill: Instant,
}

/// Connection routing and lifecycle, with no socket I/O.
impl Listener {
    /// Creates an empty listener from `settings`, the precomputed `secret` and account `gate`.
    fn new(settings: Settings, secret: Vec<u8>, gate: Gate) -> Self {
        let now = Instant::now();
        let local = SocketAddrV4::new(settings.bind, settings.port);
        let guid = ServerGuid(rand_guid());
        Self {
            settings,
            local,
            guid,
            secret,
            peers: HashMap::new(),
            pending_budget: 256,
            gate,
            next: 1,
            warn_after: now,
            available: 256,
            refill: now + Duration::from_secs(1),
        }
    }

    /// Reports `error` at most once per second across all remote peers.
    fn warning(&mut self, error: impl std::fmt::Display) {
        let now = Instant::now();
        if now >= self.warn_after {
            self.warn_after = now + Duration::from_secs(1);
            tracing::warn!(%error,"dropped UDP traffic");
        }
    }

    /// Returns responses to `payload` from `address`. Bad input is isolated to its sender.
    fn receive(&mut self, address: SocketAddrV4, payload: &[u8]) -> Vec<Vec<u8>> {
        let now = Instant::now();
        if matches!(payload.first(), Some(1 | 5 | 7)) {
            if now >= self.refill {
                self.refill = now + Duration::from_secs(1);
                self.available = 256;
            }
            if self.available == 0 {
                return Vec::new();
            }
            self.available -= 1;
            match self.offline(address, payload) {
                Ok(Some(reply)) => return vec![reply],
                Ok(None) => {}
                Err(error) => {
                    self.warning(error);
                    return Vec::new();
                }
            }
        }
        let Some(span) = self.peers.get(&address).map(|p| p.span.clone()) else {
            return Vec::new();
        };
        let result = span.in_scope(|| {
            let peer = self
                .peers
                .get_mut(&address)
                .ok_or(SessionError::Unexpected)?;
            let phase = peer.session.phase();
            let elapsed = now.saturating_duration_since(peer.started);
            let mut out = peer.session.receive_at(payload, elapsed)?;
            if phase == Phase::Request && peer.session.phase() == Phase::Incoming {
                peer.accepted_at = Some(now);
            }
            if peer.session.phase() != Phase::Connected {
                return Ok(out.replies);
            }
            if phase != Phase::Connected {
                peer.confirmation_rtt = peer
                    .accepted_at
                    .take()
                    .map(|sent| now.saturating_duration_since(sent));
                peer.login_deadline =
                    now + Duration::from_secs(self.settings.auth.login_timeout_secs);
                tracing::info!("transport connected");
            }
            let mut messages = out
                .messages
                .iter()
                .filter(|body| body.first() == Some(&0x86));
            if let Admission::Authorized { transfer, .. } = &mut peer.admission {
                for body in messages {
                    transfer.receive(body)?;
                }
                return Ok(out.replies);
            }
            if let Some(message) = messages.next()
                && !matches!(peer.admission, Admission::Refusing(_))
            {
                let admission =
                    if !matches!(peer.admission, Admission::Waiting) || messages.next().is_some() {
                        Err(AccessDenied::Denied)
                    } else {
                        let current = self.peers.get(&address).ok_or(SessionError::Unexpected)?;
                        self.gate
                            .start(current, *address.ip(), message, self.peers.values())
                    };
                let peer = self
                    .peers
                    .get_mut(&address)
                    .ok_or(SessionError::Unexpected)?;
                match admission {
                    Ok(stage) => peer.admission = stage,
                    Err(reason) => out.replies.extend(peer.deny(reason)?),
                }
            }
            Ok(out.replies)
        });
        self.finish(address, result)
    }

    /// Validates offline `payload`, returning an immediate response for `address`
    /// or `None` when Request 2 should proceed through the session.
    ///
    /// # Errors
    ///
    /// Rejects malformed probes before allocating a slot or disturbing an existing peer.
    fn offline(
        &mut self,
        address: SocketAddrV4,
        payload: &[u8],
    ) -> Result<Option<Vec<u8>>, WireError> {
        let server = self.guid;
        let reject = |reason| Datagram::Refused { reason, server }.encode().map(Some);
        let (packet, mtu) = match Datagram::decode_with_mtu(payload) {
            Err(WireError::UnsupportedProtocol) => return reject(Refusal::Incompatible),
            result => result?,
        };
        if self.settings.banned_ips.contains(address.ip()) {
            return reject(Refusal::Banned);
        }
        match packet {
            Datagram::Ping { time, .. } => Datagram::Pong { time, server }.encode().map(Some),
            Datagram::Request1 => Datagram::Reply1(server).encode_with_mtu(mtu).map(Some),
            Datagram::Request2 {
                server: target,
                client,
            } => {
                if target != self.local {
                    return reject(Refusal::Failed);
                }
                // The native client can retry before acknowledging a password refusal.
                if self
                    .peers
                    .get(&address)
                    .is_some_and(|p| p.session.phase() == Phase::Closing)
                {
                    self.peers.remove(&address);
                }
                if let Some(peer) = self.peers.get(&address) {
                    if peer.session.client() != Some(client)
                        || peer.session.phase() != Phase::Request
                    {
                        return reject(Refusal::AlreadyConnected);
                    }
                    return Ok(None);
                }
                if self
                    .peers
                    .values()
                    .any(|peer| peer.session.client() == Some(client))
                {
                    return reject(Refusal::AlreadyConnected);
                }
                if self.peers.len() >= self.pending_budget
                    && self
                        .peers
                        .values()
                        .filter(|peer| peer.player().is_none())
                        .take(self.pending_budget)
                        .count()
                        == self.pending_budget
                {
                    return reject(Refusal::Full);
                }
                let mut slots = [SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0); 10];
                slots[0] = self.local;
                let session =
                    Session::new(server, self.local, address, slots).after_probe(mtu, &self.secret);
                let span = tracing::info_span!("session", client_id = self.next);
                self.next = self.next.wrapping_add(1);
                self.peers.insert(
                    address,
                    Peer {
                        started: Instant::now(),
                        admission: Admission::Waiting,
                        accepted_at: None,
                        confirmation_rtt: None,
                        login_deadline: Instant::now(),
                        session,
                        span,
                    },
                );
                Ok(None)
            }
            _ => Err(WireError::UnexpectedId),
        }
    }

    /// Processes `result` for `address`, releasing a failed or closed slot.
    ///
    /// Returns only valid outbound packets. Expiry is a local lifecycle event.
    fn finish(
        &mut self,
        address: SocketAddrV4,
        result: Result<Vec<Vec<u8>>, SessionError>,
    ) -> Vec<Vec<u8>> {
        if (result.is_err()
            || self
                .peers
                .get(&address)
                .is_some_and(|p| p.session.phase() == Phase::Closed))
            && let Some(peer) = self.peers.remove(&address)
        {
            if let Some(id) = peer.player() {
                tracing::info!(parent:&peer.span,player_id=id.0,"player disconnected");
            }
            tracing::debug!(parent:&peer.span,reason=?result.as_ref().err(),"session released");
        }
        match result {
            Ok(packets) => packets,
            Err(error) => {
                if error != SessionError::Timeout {
                    self.warning(error);
                }
                Vec::new()
            }
        }
    }

    /// Processes one timer pass using `addresses` as reusable scratch space.
    ///
    /// Sends due packets, including authenticated `world` data, over `socket`. During `shutdown` only established
    /// connections receive a final ordered disconnect.
    ///
    /// # Errors
    ///
    /// Propagates listener-wide socket failures.
    async fn tick(
        &mut self,
        socket: &UdpSocket,
        addresses: &mut Vec<SocketAddrV4>,
        world: &Prepared,
        shutdown: bool,
    ) -> anyhow::Result<()> {
        addresses.clear();
        addresses.extend(self.peers.keys().copied());
        for &address in addresses.iter() {
            let Some(peer) = self.peers.get_mut(&address) else {
                continue;
            };
            let result = peer.span.clone().in_scope(|| {
                if shutdown && peer.session.phase() == Phase::Connected {
                    peer.session.kick()
                } else {
                    let mut packets = peer.session.poll(peer.started.elapsed())?;
                    packets.extend(peer.poll_login()?);
                    if !shutdown
                        && peer.session.phase() == Phase::Connected
                        && let Admission::Authorized {
                            transfer, player, ..
                        } = &mut peer.admission
                    {
                        transfer.poll(&world.setup, &mut peer.session, &mut packets)?;
                        transfer.join.poll(
                            &self.gate,
                            *player,
                            &world.content,
                            &mut peer.session,
                            &mut packets,
                        )?;
                    }
                    Ok(packets)
                }
            });
            let packets = self.finish(address, result);
            self.send(socket, address, packets).await?;
        }
        Ok(())
    }

    /// Submits `packets` in order to `address` through `socket`.
    ///
    /// # Errors
    ///
    /// Reports a partial UDP write or fatal socket failure. A peer-specific
    /// network error releases only the affected session.
    async fn send(
        &mut self,
        socket: &UdpSocket,
        address: SocketAddrV4,
        packets: Vec<Vec<u8>>,
    ) -> anyhow::Result<()> {
        for packet in packets {
            match socket.send_to(&packet, address).await {
                Ok(size) => ensure!(size == packet.len(), "partial UDP send"),
                Err(error) if peer_error(&error) => {
                    self.peers.remove(&address);
                    self.warning(error);
                    break;
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

/// Returns whether `error` can result from a remote UDP endpoint going away.
fn peer_error(error: &std::io::Error) -> bool {
    use std::io::ErrorKind;
    matches!(
        error.kind(),
        ErrorKind::ConnectionReset
            | ErrorKind::ConnectionRefused
            | ErrorKind::HostUnreachable
            | ErrorKind::NetworkUnreachable
    )
}

/// Returns a process-local opaque server identity independent of account data.
fn rand_guid() -> [u8; 8] {
    use std::hash::{BuildHasher, RandomState};
    RandomState::new()
        .hash_one(std::process::id())
        .to_be_bytes()
}

/// Owns the socket and account worker for `settings`, `secret`, the migrated `db` and the prepared `world`.
///
/// # Errors
///
/// Propagates listener failures and reports an unexpected worker termination.
pub(super) async fn run(
    settings: Settings,
    secret: Vec<u8>,
    db: rusqlite::Connection,
    world: Prepared,
) -> anyhow::Result<()> {
    let policy = settings.auth;
    let (gate, jobs) = Gate::new(policy);
    let worker = tokio::task::spawn_blocking(move || auth::work(db, policy, jobs));
    let result = serve(Listener::new(settings, secret, gate), world).await;
    worker
        .await
        .context("account worker stopped unexpectedly")?;
    result
}

/// Reports the running build, policy and effective capacity of `listener` and the prepared `world`.
///
/// Deliberately excludes all secret values and account-specific fields.
fn startup(listener: &Listener, world: &Bootstrap) {
    let config = &listener.settings;
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        game_version = VERSION,
        mode = "nosteam",
        "Ruzoid dedicated server"
    );
    tracing::info!(
        name = %config.name,
        address = %listener.local,
        max_players = config.auth.max_players,
        "UDP server started"
    );
    tracing::info!(
        registration = config.auth.auto_register,
        protected = !listener.secret.is_empty(),
        login_timeout_secs = config.auth.login_timeout_secs,
        ping_limit_ms = config.auth.ping_limit_ms,
        "password admission ready"
    );
    tracing::info!(console=%config.logging.console,file=%config.logging.file,"logging levels");
    if config.legacy_connections.is_some() {
        tracing::warn!("legacy max_connections ignored, use auth.max_players");
    }
    tracing::info!(
        capacity = world.capacity,
        regions = world.regions.len(),
        details_parts = world.details.count(),
        "world setup ready"
    );
}

/// Runs `listener` with shared `world` messages until Ctrl+C, servicing all UDP and account timers.
///
/// # Errors
///
/// Propagates bind, socket and shutdown signal failures.
async fn serve(mut listener: Listener, world: Prepared) -> anyhow::Result<()> {
    let socket = UdpSocket::bind(listener.local)
        .await
        .context("bind UDP listener")?;
    let mut addresses = Vec::with_capacity(listener.settings.auth.max_players);
    let mut buffer = vec![0u8; 65535];
    let mut timer = tokio::time::interval(Duration::from_millis(20));
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let stop = tokio::signal::ctrl_c();
    tokio::pin!(stop);
    startup(&listener, &world.setup);
    loop {
        tokio::select! {
            result=&mut stop=>{
                result?;
                listener.tick(&socket,&mut addresses,&world,true).await?;
                tracing::info!(sessions=listener.peers.len(),"UDP server stopped");
                return Ok(())
            }
            _=timer.tick()=>listener.tick(&socket,&mut addresses,&world,false).await?,
            received=socket.recv_from(&mut buffer)=>{
                let (size,source)=match received{
                    Ok(pair)=>pair,
                    Err(error) if peer_error(&error)=>{listener.warning(error);continue}
                    Err(error)=>return Err(error.into()),
                };
                let SocketAddr::V4(address)=source else{continue};
                let input=buffer.get_mut(..size).context("invalid UDP receive size")?;
                let packets=listener.receive(address,input);
                input.fill(0);
                listener.send(&socket,address,packets).await?;
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/udp.rs"]
mod tests;
