//! Single-owner IPv4 socket loop. Each endpoint has independent transport state.
mod auth;
mod calendar;
mod entry;
mod game;
mod join;
mod packets;
mod replication;
mod shutdown;
mod tickets;
mod transfer;
use crate::bootstrap::{Bootstrap, Prepared};

use crate::settings::Settings;
use anyhow::{Context, ensure};
use auth::{Admission, Gate};
use net::{Phase, Session, SessionError};
use protocol::{
    login::{AccessDenied, VERSION},
    raknet::{Channel, ClientGuid, Control, Datagram, Refusal, ServerGuid, SystemIndex, WireError},
};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    time::Duration,
};
use tokio::{
    net::UdpSocket,
    time::{Instant, MissedTickBehavior},
};

/// One endpoint with transport and game admission state.
struct Peer {
    /// Connection generation, independent of the reusable transport index.
    id: world::simulation::SessionId,
    /// Stable key for releasing the index even after the session clears its identity.
    guid: ClientGuid,
    /// Remaining inbound bytes before account admission, including control traffic.
    handshake_bytes: usize,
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

/// Correlates transport and application progress without exposing client data.
impl Peer {
    /// Returns the last known admission stage even if the transport has closed.
    fn progress(&self) -> &'static str {
        match &self.admission {
            Admission::Waiting if self.confirmation_rtt.is_none() => "handshake",
            Admission::Waiting => "login",
            Admission::Probed => "status_probe",
            Admission::Checking { .. } => "account_check",
            Admission::Refusing(_) => "login_refused",
            Admission::Authorized { transfer, .. } => transfer.progress(),
        }
    }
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
    /// Live GUIDs and their independent, reusable RakNet indices.
    clients: HashMap<ClientGuid, SystemIndex>,
    /// Vacant indices below the high-water mark, lowest first.
    released: BinaryHeap<Reverse<SystemIndex>>,
    /// Internal memory budget for unauthenticated handshakes only.
    pending_budget: usize,
    /// Rate-limited account admission.
    gate: Gate,
    /// Bounded handoff to the sole owner of the running world.
    game: game::Game,
    /// Account-specific ordering signals for departures before the next profile read.
    departing: HashMap<world::simulation::PlayerId, tokio::sync::oneshot::Receiver<()>>,
    /// Next process-local connection number.
    next: u64,
    /// Earliest allowed client-triggered warning across this listener.
    warn_after: Instant,
    /// Sessions whose local player delivery has been acknowledged.
    online: usize,
    /// Remaining stateless response budget for the current second.
    available: u16,
    /// Time of next admission budget refill.
    refill: Instant,
}

/// Connection routing and lifecycle, with no socket I/O.
impl Listener {
    /// Creates a listener from `settings`, the precomputed `secret`, account `gate`
    /// and the command endpoint for `game`.
    fn new(settings: Settings, secret: Vec<u8>, gate: Gate, game: game::Game) -> Self {
        let now = Instant::now();
        let local = SocketAddrV4::new(settings.bind, settings.port);
        let guid = ServerGuid(rand_guid());
        let pending_budget = settings.auth.pending_handshakes;
        Self {
            settings,
            local,
            guid,
            secret,
            peers: HashMap::new(),
            clients: HashMap::new(),
            released: BinaryHeap::new(),
            pending_budget,
            gate,
            game,
            departing: HashMap::new(),
            next: 1,
            warn_after: now,
            online: 0,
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
            // Bound retained input even if a pending peer sends many fragments
            // or ordered records without ever completing its Login.
            if peer.player().is_none() {
                peer.handshake_bytes = peer
                    .handshake_bytes
                    .checked_sub(payload.len())
                    .ok_or(SessionError::Limit)?;
            }
            let phase = peer.session.phase();
            let elapsed = now.saturating_duration_since(peer.started);
            let mut out = peer.session.receive_at(payload, elapsed)?;
            if let Admission::Authorized {
                transfer,
                player,
                username,
                ..
            } = &mut peer.admission
                && transfer.join.entry.confirm(&mut peer.session)?
            {
                self.online += 1;
                tracing::info!(
                    player_id = player.0,
                    username = ?username,
                    online_id = i16::from(transfer.slot.0) * 4,
                    returning = transfer.join.returning(),
                    entry_ms = elapsed.as_millis(),
                    online = self.online,
                    capacity = self.settings.auth.max_players,
                    "player entered world"
                );
            }
            if phase == Phase::Request {
                match peer.session.phase() {
                    Phase::Incoming => peer.accepted_at = Some(now),
                    Phase::Closing => tracing::debug!("transport password rejected"),
                    _ => {}
                }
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
                tracing::debug!(
                    handshake_ms = elapsed.as_millis(),
                    confirmation_us = peer.confirmation_rtt.map(|rtt| rtt.as_micros()),
                    "transport connected"
                );
            }
            if out.messages.iter().any(|body| body.first() == Some(&0x2c)) {
                out.replies.extend(
                    peer.session
                        .send(&Control::VOICE_DISABLED.encode(), Some(Channel(0)))?,
                );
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
                && !matches!(peer.admission, Admission::Refusing(_) | Admission::Probed)
            {
                let admission =
                    if !matches!(peer.admission, Admission::Waiting) || messages.next().is_some() {
                        Err(AccessDenied::Denied)
                    } else if message.starts_with(&[0x86, 0, 116]) {
                        let confirmed = self
                            .peers
                            .values()
                            .filter(|p| p.session.phase() == Phase::Connected)
                            .count();
                        let probe = self
                            .peers
                            .get_mut(&address)
                            .ok_or(SessionError::Unexpected)?;
                        out.replies.extend(probe.answer_probe(
                            message,
                            confirmed,
                            self.settings.auth.max_players,
                        )?);
                        return Ok(out.replies);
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
        let reject = |reason| {
            tracing::trace!(?reason, "offline request refused");
            Datagram::Refused { reason, server }.encode().map(Some)
        };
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
                    self.remove(address, "replaced closing transport");
                }
                if let Some(peer) = self.peers.get(&address) {
                    if peer.session.client() != Some(client)
                        || peer.session.phase() != Phase::Request
                    {
                        return reject(Refusal::AlreadyConnected);
                    }
                    return Ok(None);
                }
                if self.clients.contains_key(&client) {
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
                // With no holes, live indices form the dense prefix 0..len.
                let index = match self.released.pop() {
                    Some(Reverse(index)) => index,
                    None => {
                        let Ok(next) = u16::try_from(self.clients.len()) else {
                            return reject(Refusal::Full);
                        };
                        SystemIndex(next)
                    }
                };
                self.clients.insert(client, index);
                let session = Session::new(server, self.local, address, slots)
                    .with_system_index(index)
                    .after_probe(mtu, &self.secret);
                let span = tracing::info_span!("session", client_id = self.next);
                tracing::debug!(parent: &span, system_index = index.0, mtu_bytes = mtu.bytes(), "handshake started");
                let id = world::simulation::SessionId(self.next);
                self.next = self.next.wrapping_add(1);
                self.peers.insert(
                    address,
                    Peer {
                        id,
                        guid: client,
                        handshake_bytes: 64 * 1024,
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

    /// Releases the peer at `address` once and logs the local `reason` and last stage.
    ///
    /// Returns the detached peer, or `None` if it was already gone.
    fn remove(&mut self, address: SocketAddrV4, reason: impl std::fmt::Display) -> Option<Peer> {
        let mut peer = self.peers.remove(&address)?;
        let stage = peer.progress();
        if let Admission::Authorized {
            player,
            username,
            transfer,
            ..
        } = &peer.admission
        {
            if matches!(
                transfer.join.entry,
                entry::Entry::InWorld { visit: None, .. }
            ) {
                self.online = self.online.saturating_sub(1);
            }
            tracing::info!(parent: &peer.span,
                player_id = player.0,
                username = ?username,
                slot = transfer.slot.0,
                stage, %reason,
                session_ms = peer.started.elapsed().as_millis(),
                online = self.online,
                "player disconnected"
            );
        } else {
            tracing::debug!(parent: &peer.span, stage, %reason,
                session_ms = peer.started.elapsed().as_millis(), "session released");
        }
        if let Admission::Authorized {
            player, transfer, ..
        } = &mut peer.admission
            && let Some(queued) = transfer.join.entry.finish()
        {
            self.departing.insert(*player, queued);
        }
        if let Some(index) = self.clients.remove(&peer.guid) {
            self.released.push(Reverse(index));
        }
        Some(peer)
    }

    /// Processes `result` for `address`, releasing a failed or closed slot.
    ///
    /// Returns only valid outbound packets. Expiry is a local lifecycle event.
    fn finish(
        &mut self,
        address: SocketAddrV4,
        result: Result<Vec<Vec<u8>>, SessionError>,
    ) -> Vec<Vec<u8>> {
        match result {
            Ok(packets) => {
                if let Some(peer) = self.peers.get(&address)
                    && peer.session.phase() == Phase::Closed
                {
                    let reason = if peer.player().is_some() {
                        "client disconnect"
                    } else {
                        "transport closed"
                    };
                    self.remove(address, reason);
                }
                packets
            }
            Err(error) => {
                let peer = self.remove(address, &error);
                if error != SessionError::Timeout && peer.is_none_or(|peer| peer.player().is_none())
                {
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
        self.departing.retain(|_, queued| {
            matches!(
                queued.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty)
            )
        });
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
                    let checking = matches!(peer.admission, Admission::Checking { .. });
                    packets.extend(peer.poll_login()?);
                    if checking && let Some(player) = peer.player() {
                        use crate::events::{Action, Edit, Event, Notice};
                        let event = Event {
                            session: peer.id,
                            action: Action::Admission(player),
                        };
                        if !self.game.events.permits(event, Edit::None) {
                            packets.extend(peer.deny(protocol::login::AccessDenied::Denied)?);
                            return Ok(packets);
                        }
                        self.game.events.emit(Notice::Applied(event));
                    }
                    if !shutdown
                        && peer.session.phase() == Phase::Connected
                        && let Admission::Authorized {
                            transfer,
                            player,
                            username,
                            ..
                        } = &mut peer.admission
                        && !self.departing.contains_key(player)
                    {
                        transfer.poll(&world.setup, &mut peer.session, &mut packets)?;
                        transfer.join.poll(
                            &self.gate,
                            *player,
                            &world.content,
                            &mut peer.session,
                            &mut packets,
                        )?;
                        transfer.join.play(
                            entry::Context {
                                game: &self.game,
                                gate: &self.gate,
                                content: &world.content,
                                player: *player,
                                session: peer.id,
                                slot: transfer.slot,
                                username,
                                ip: *address.ip(),
                            },
                            &mut peer.session,
                            &mut packets,
                        )?;
                    }
                    Ok(packets)
                }
            });
            let packets = self.finish(address, result);
            self.send(socket, address, packets).await?;
            if shutdown {
                self.remove(address, "server shutdown");
            }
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
                    if self
                        .remove(address, error.kind())
                        .is_none_or(|peer| peer.player().is_none())
                    {
                        self.warning(error);
                    }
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
/// Restores validated `drops`, stationary `slots` and furniture `layout` before admitting the first player.
///
/// # Errors
///
/// Rejects invalid object snapshots before spawning workers. Propagates
/// listener failures and reports an unexpected worker termination.
pub(super) async fn run(
    settings: Settings,
    secret: Vec<u8>,
    db: rusqlite::Connection,
    world: Prepared,
    drops: Vec<(crate::profiles::FloorDrop, protocol::character::Clothing)>,
    slots: Vec<crate::profiles::Stationary>,
    layout: world::furniture::Layout,
) -> anyhow::Result<()> {
    let policy = settings.auth;
    let (gate, jobs) = Gate::new(policy);
    let (game, mut simulation) = game::Game::channel(policy.max_players);
    simulation.restore(
        drops,
        slots,
        layout,
        world.content.definitions.clone(),
        world.actions.clone(),
    )?;
    let reset = world.content.reset_id;
    let models = world.vehicles.clone();
    let parts = world.car_parts.clone();
    let cargo_definitions = world.content.definitions.clone();
    let parking = world
        .content
        .spawns
        .first()
        .and_then(|(_, jobs)| jobs.iter().find(|(job, _)| job == "unemployed"))
        .and_then(|(_, points)| points.first())
        .copied()
        .and_then(world::vehicles::geometry::parking_near);
    let (db, directory, windows, calendar, vehicles, sedan, radios, symbols, coverage) =
        tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
            let directory = replication::factions::Directory::load(&db, reset)?;
            let windows =
                replication::windows::Changes::load(&db, reset)?.with_indoor_plants(reset)?;
            let calendar = calendar::Calendar::load(&db, reset)?;
            let radios = replication::Receivers::load(&db, reset, calendar.queued)?;
            let symbols = replication::symbols::Directory::load(&db, reset)?;
            let vehicles = crate::vehicles::load(&db, reset, models)?;
            let sedan = crate::vehicles::sedan::load(&db, reset, &vehicles, &parts, parking)?;
            let sedan = sedan
                .map(|car| {
                    crate::profiles::cargo_items(&db, reset, car.id, &cargo_definitions)
                        .map(|cargo| (car, cargo))
                })
                .transpose()?;
            let coverage = world::geometry::Coverage::open();
            if coverage.is_none() {
                tracing::warn!("incomplete base coverage, server map reports disabled");
            }
            Ok((
                db, directory, windows, calendar, vehicles, sedan, radios, symbols, coverage,
            ))
        })
        .await
        .context("world change, vehicle, calendar and faction loader failed")??;
    simulation.calendar = calendar;
    simulation.set_faction_map(settings.faction_map);
    simulation.set_station(world.content.frequency)?;
    simulation.restore_radios(radios);
    simulation.restore_symbols(symbols);
    simulation.restore_factions(directory);
    simulation.restore_windows(windows.with_lamps(&world.lamps));
    simulation.restore_vehicles(vehicles);
    if let Some((car, cargo)) = sedan {
        simulation.install_sedan(car, world.car_parts.clone(), &game, cargo)?;
    }
    simulation.restore_coverage(coverage);
    let definitions = world.content.definitions.clone();
    let worker = tokio::task::spawn_blocking(move || auth::work(db, policy, jobs, &definitions));
    let clock = tokio::spawn(simulation.run(gate.writer(), world.content.reset_id));
    let result = serve(Listener::new(settings, secret, gate, game), world).await;
    clock.await.context("simulation stopped unexpectedly")??;
    let saved = worker
        .await
        .context("account worker stopped unexpectedly")?;
    result?.finish(saved).await?;
    ensure!(saved, "one or more world checkpoints failed");
    Ok(())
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
        pending_handshakes = listener.pending_budget,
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
/// Returns only the transports waiting for the result of the final checkpoint.
///
/// # Errors
///
/// Propagates bind, socket and shutdown signal failures.
async fn serve(mut listener: Listener, world: Prepared) -> anyhow::Result<shutdown::Closing> {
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
                let closing=shutdown::Closing::detach(&mut listener,socket);
                listener.tick(closing.socket(),&mut addresses,&world,true).await?;
                return Ok(closing);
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
