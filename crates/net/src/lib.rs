//! In-memory server-side RakNet sessions for the captured IPv4 profile.
//!
//! The caller owns sockets, time, peer routing and periodic polling. Payloads may
//! contain private game data. Never log message bodies. See [`Session`].

mod receive;
mod send;

use protocol::raknet::{Mtu, Refusal};
/// Outbound policy and optional delivery reports.
pub use send::{Mode, Receipt, ReceiptId};
use std::time::Duration;

/// Mask for modulo-2²⁴ counters.
const MASK: u32 = 0xff_ffff;
/// Distance at which a serial number is considered old.
const HALF: u32 = 1 << 23;

use protocol::raknet::{
    Ack, AddressList, Channel, ClientGuid, Control, Datagram, Delivery, ReliableIndex, ServerGuid,
    SystemIndex, WireError,
};
use receive::Receiver;
use send::Sender;
use std::net::SocketAddrV4;
use thiserror::Error;

/// Transport progress visible to a [`Session`] owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Waiting for the first offline probe.
    Probe,
    /// Waiting for the endpoint and client identifier.
    Request2,
    /// Waiting for the connected request.
    Request,
    /// Acceptance sent, awaiting the client's echo.
    Incoming,
    /// Transport established. Game authentication is separate.
    Connected,
    /// Waiting for confirmation of a disconnect or password rejection.
    Closing,
    /// Disconnected or rejected. Discard this session.
    Closed,
}

/// A failed [`Session`] operation. No peer data or message bytes are retained.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SessionError {
    /// Malformed or unsupported transport layout.
    #[error(transparent)]
    Wire(
        /// Original codec error.
        #[from]
        WireError,
    ),
    /// Message incompatible with the current phase or direction.
    #[error("unexpected message in this session phase")]
    Unexpected,
    /// Endpoint, client identifier or echoed time mismatch.
    #[error("connection fields do not match the handshake")]
    Mismatch,
    /// Local resource or counter budget exhausted.
    #[error("session limit exceeded")]
    Limit,
    /// Inconsistent fragment or ordered message metadata.
    #[error("conflicting delivery metadata")]
    Conflict,
    /// Handshake, inactivity, fragment or retransmission deadline expired.
    #[error("transport timed out")]
    Timeout,
    /// ACK extends past the last sent sequence.
    #[error("acknowledgement includes an unsent datagram")]
    Unsent,
}

/// Owned results of a successful [`Session::receive`] call.
#[derive(Default)]
pub struct Outcome {
    /// Complete UDP payloads to send back to this peer in order.
    pub replies: Vec<Vec<u8>>,
    /// Complete game envelopes and opaque voice requests, including their IDs.
    /// These may contain credentials and must stay out of logs.
    pub messages: Vec<Vec<u8>>,
}

/// One direct IPv4 peer. Establishment checks continuity of the handshake
/// fields only. The caller must handle authentication separately.
///
/// # Examples
///
/// ```
/// use net::{Session, Phase};
/// use protocol::raknet::{Datagram, ServerGuid};
/// let local = "192.0.2.1:16261".parse()?;
/// let peer = "192.0.2.2:30000".parse()?;
/// let server = ServerGuid([1; 8]);
/// let mut session = Session::new(server, local, peer, [local; 10]);
/// let response = session.receive(&Datagram::Request1.encode()?, [0; 8])?;
/// assert_eq!(response.replies, [Datagram::Reply1(server).encode()?]);
/// assert_eq!(session.phase(), Phase::Request2);
/// assert_eq!(session.pending_count(), 0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct Session {
    /// Identifier shared by both offline replies.
    server: ServerGuid,
    /// Endpoint advertised to this peer.
    local: SocketAddrV4,
    /// Remote address supplied by the owner.
    peer: SocketAddrV4,
    /// Server address slots for acceptance.
    addresses: AddressList,
    /// Transport index advertised in acceptance, unrelated to a game slot.
    system_index: SystemIndex,
    /// Current transport milestone.
    phase: Phase,
    /// Identity from Request 2, checked against the connected request.
    client: Option<ClientGuid>,
    /// Token sent in acceptance, checked against incoming confirmation.
    echo: Option<[u8; 8]>,
    /// State of datagrams arriving from this client.
    rx: Receiver,
    /// Server counters and outstanding acknowledgements.
    tx: Sender,
    /// Deadline relative to creation, governed by the current phase.
    deadline: Duration,
    /// Time of the last server latency probe.
    last_ping: Duration,
    /// Token of the latest unanswered ping.
    ping: Option<[u8; 8]>,
    /// Optional transport secret, independent of game credentials.
    password: Vec<u8>,
}

/// Synchronous operations with caller-driven timers. See the [session example](Self).
impl Session {
    /// Creates a [session](Self) for `peer` reaching `local`. Both offline
    /// replies use `server` and acceptance uses the supplied `addresses`.
    pub fn new(
        server: ServerGuid,
        local: SocketAddrV4,
        peer: SocketAddrV4,
        addresses: AddressList,
    ) -> Self {
        Self {
            server,
            local,
            peer,
            addresses,
            system_index: SystemIndex(0),
            phase: Phase::Probe,
            client: None,
            echo: None,
            rx: Receiver::default(),
            tx: Sender::default(),
            deadline: Duration::from_secs(10),
            last_ping: Duration::ZERO,
            ping: None,
            password: Vec::new(),
        }
    }

    /// Sets the listener-assigned transport `index` before the handshake.
    ///
    /// Returns the configured [session](Session). The listener reserves a
    /// distinct index for each live endpoint until its transport is removed.
    /// Single-peer callers can keep the default index zero.
    ///
    /// # Examples
    ///
    /// ```
    /// use net::Session;
    /// use protocol::raknet::{ServerGuid, SystemIndex};
    /// let local = "127.0.0.1:16261".parse()?;
    /// let peer = "127.0.0.1:30001".parse()?;
    /// let session = Session::new(ServerGuid([1; 8]), local, peer, [local; 10])
    ///     .with_system_index(SystemIndex(1));
    /// assert_eq!(session.phase(), net::Phase::Probe);
    /// # Ok::<(), std::net::AddrParseError>(())
    /// ```
    #[must_use]
    pub fn with_system_index(mut self, index: SystemIndex) -> Self {
        self.system_index = index;
        self
    }

    /// Resumes [Self::new] after a stateless first probe for `mtu`.
    ///
    /// The caller validates `password` as at most 255 printable ASCII bytes.
    /// Empty disables the password requirement. The session owns a private copy.
    pub fn after_probe(mut self, mtu: Mtu, password: &[u8]) -> Self {
        self.phase = Phase::Request2;
        self.tx.mtu = mtu;
        self.password = password.to_vec();
        self
    }

    /// Returns the current [transport milestone](Phase). See [`Session`].
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Returns how many reliable datagrams still await an ACK. See [`Session`].
    pub fn pending_count(&self) -> usize {
        self.tx.pending()
    }

    /// Returns reliable UDP payloads for a complete game envelope `body` or
    /// voice reply. Supply `channel` for ordered delivery, or `None` for unordered.
    /// Messages above MTU minus 60 bytes use up to 64 parts. The caller sends the
    /// result in order and owns the bytes. See [`Session`] for setup.
    ///
    /// # Errors
    ///
    /// Requires an established connection and a supported envelope. Rejects
    /// excessive sizes, exhausted counters and a full adaptive pending
    /// queue. A rejected send leaves the session unchanged.
    pub fn send(
        &mut self,
        body: &[u8],
        channel: Option<Channel>,
    ) -> Result<Vec<Vec<u8>>, SessionError> {
        self.send_with(body, channel.map_or(Mode::Reliable, Mode::Ordered), None)
    }

    /// Returns the peer identity supplied during setup, if known. See [Session].
    pub fn client(&self) -> Option<ClientGuid> {
        self.client
    }

    /// Returns the last smoothed round-trip estimate, absent until a timed sample. See [Self::poll].
    pub fn rtt(&self) -> Option<Duration> {
        self.tx.latency.smoothed
    }

    /// Returns the base retransmission timeout before backoff. See [Self::poll].
    pub fn rto(&self) -> Duration {
        self.tx.latency.timeout()
    }

    /// Takes all completed delivery notifications, including losses on close. See [Self::send_with].
    pub fn take_receipts(&mut self) -> Vec<Receipt> {
        std::mem::take(&mut self.tx.receipts)
    }

    /// Returns the UDP payloads for `body` using `mode` and optional local `receipt`.
    ///
    /// Larger bodies use reliable fragments. Drain [Self::take_receipts] to release
    /// receipt identifiers. See [Session] for connection setup.
    ///
    /// # Errors
    ///
    /// Rejects invalid envelopes, inactive sessions, duplicate identifiers and
    /// exhausted send windows without consuming counters.
    pub fn send_with(
        &mut self,
        body: &[u8],
        mode: Mode,
        receipt: Option<ReceiptId>,
    ) -> Result<Vec<Vec<u8>>, SessionError> {
        if self.phase != Phase::Connected
            || !(matches!(body, [0x86, _, _, ..])
                || matches!(Control::decode(body), Ok(Control::VoiceReply(_))))
        {
            return Err(SessionError::Unexpected);
        }
        self.tx.send(body, mode, receipt)
    }

    /// Sends an ordered disconnect and waits for ACKs or a two-second deadline.
    ///
    /// Forward the returned datagrams and keep calling [Self::poll] until closed.
    ///
    /// # Errors
    ///
    /// Requires a connected peer and available send credit. Failure leaves the session unchanged.
    pub fn kick(&mut self) -> Result<Vec<Vec<u8>>, SessionError> {
        if self.phase != Phase::Connected {
            return Err(SessionError::Unexpected);
        }
        let packets = self
            .tx
            .reliable(&Control::Disconnect.encode(), Some(Channel(0)))?;
        self.closing();
        Ok(packets)
    }

    /// Begins the bounded final acknowledgement period.
    fn closing(&mut self) {
        self.phase = Phase::Closing;
        self.deadline = self.tx.now.saturating_add(Duration::from_secs(2));
    }

    /// Releases the session's buffers while preserving completed local reports.
    fn close(&mut self) {
        self.phase = Phase::Closed;
        self.rx = Receiver::default();
        self.tx.clear();
        self.client = None;
        self.echo = None;
        self.password.fill(0);
    }

    /// Advances to monotonic `elapsed` time since session creation.
    ///
    /// # Errors
    ///
    /// Reports clock reversal, use after close, handshake, assembly or idle expiry.
    fn advance(&mut self, elapsed: Duration) -> Result<(), SessionError> {
        if elapsed < self.tx.now || self.phase == Phase::Closed {
            return Err(SessionError::Unexpected);
        }
        self.tx.now = elapsed;
        if self.phase == Phase::Closing && (self.tx.pending() == 0 || elapsed >= self.deadline) {
            self.close();
        } else if elapsed >= self.deadline || self.rx.expired(elapsed) {
            self.close();
            return Err(SessionError::Timeout);
        }
        Ok(())
    }

    /// Runs retries, keepalive and expiry at `elapsed` since creation.
    ///
    /// Call periodically even without input. Send returned datagrams in order.
    /// Discard the session once [Phase::Closed] is reached.
    ///
    /// # Examples
    ///
    /// ```
    /// use net::Session;
    /// use protocol::raknet::ServerGuid;
    /// use std::time::Duration;
    /// let local="127.0.0.1:16261".parse()?;
    /// let peer="127.0.0.1:30000".parse()?;
    /// let mut session=Session::new(ServerGuid([1;8]),local,peer,[local;10]);
    /// assert!(session.poll(Duration::from_millis(20))?.is_empty());
    /// # Ok::<(),Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Rejects expired sessions, clock reversal or exhausted retry budgets.
    /// Any failure closes this session.
    pub fn poll(&mut self, elapsed: Duration) -> Result<Vec<Vec<u8>>, SessionError> {
        let result = self.advance(elapsed).and_then(|()| self.timers());
        if result.is_err() {
            self.close();
        }
        result
    }

    /// Returns due packets for the current time, including periodic latency probes.
    ///
    /// # Errors
    ///
    /// Exhaustion of the retry or clock budget invalidates the session.
    fn timers(&mut self) -> Result<Vec<Vec<u8>>, SessionError> {
        let mut packets = self.tx.retry()?;
        if self.phase == Phase::Connected
            && self.tx.now.saturating_sub(self.last_ping) >= Duration::from_secs(5)
        {
            let token = u64::try_from(self.tx.now.as_millis())
                .map_err(|_| SessionError::Limit)?
                .to_be_bytes();
            packets.extend(
                self.tx
                    .send(&Control::Ping(token).encode(), Mode::Unreliable, None)?,
            );
            self.last_ping = self.tx.now;
            self.ping = Some(token);
        }
        Ok(packets)
    }

    /// Processes `payload` at `elapsed` since creation. Use alongside [Self::poll].
    ///
    /// The result includes immediate ACKs, negative feedback and requested retries.
    ///
    /// # Errors
    ///
    /// Clock, protocol and transport failures close the session as in [Self::receive].
    pub fn receive_at(
        &mut self,
        payload: &[u8],
        elapsed: Duration,
    ) -> Result<Outcome, SessionError> {
        if let Err(e) = self.advance(elapsed) {
            self.close();
            return Err(e);
        }
        if self.phase == Phase::Closed {
            return Ok(Outcome::default());
        }
        let Ok(ms) = u64::try_from(elapsed.as_millis()) else {
            self.close();
            return Err(SessionError::Limit);
        };
        self.receive(payload, ms.to_be_bytes())
    }

    /// Consumes one whole UDP `payload` from this peer. The caller provides
    /// opaque `now` bytes for any acceptance or pong. Returns ordered [`Outcome`]
    /// batches, including an ACK for duplicate data. See [`Session`].
    ///
    /// # Errors
    ///
    /// Any decoding, state or resource error closes this session, releases its
    /// queued data and discards all output from the failing call.
    pub fn receive(&mut self, payload: &[u8], now: [u8; 8]) -> Result<Outcome, SessionError> {
        let result = self.process(payload, now);
        if result.is_err()
            || self.phase == Phase::Closed
            || (self.phase == Phase::Closing && self.tx.pending() == 0)
        {
            self.close();
        }
        result
    }

    /// Routes `payload` and stamps any responses with `now`.
    ///
    /// # Errors
    ///
    /// Propagates wire errors, invalid transitions and exhausted budgets.
    /// The caller discards the entire session on failure.
    fn process(&mut self, payload: &[u8], now: [u8; 8]) -> Result<Outcome, SessionError> {
        let mut out = Outcome::default();
        let (packet, mtu) = match Datagram::decode_with_mtu(payload) {
            Err(WireError::UnsupportedProtocol)
                if matches!(self.phase, Phase::Probe | Phase::Request2)
                    && payload.first() == Some(&5) =>
            {
                out.replies.push(
                    Datagram::Refused {
                        reason: Refusal::Incompatible,
                        server: self.server,
                    }
                    .encode()?,
                );
                self.phase = Phase::Closed;
                return Ok(out);
            }
            result => result?,
        };
        match (self.phase, packet) {
            (Phase::Probe, Datagram::Ping { time, .. }) => {
                out.replies.push(
                    Datagram::Pong {
                        time,
                        server: self.server,
                    }
                    .encode()?,
                );
            }
            (Phase::Probe | Phase::Request2, Datagram::Request1) => {
                self.tx.mtu = mtu;
                out.replies
                    .push(Datagram::Reply1(self.server).encode_with_mtu(mtu)?);
                self.phase = Phase::Request2;
            }
            (
                Phase::Request | Phase::Incoming | Phase::Connected | Phase::Closing,
                Datagram::Request1,
            ) => {
                out.replies
                    .push(Datagram::Reply1(self.server).encode_with_mtu(mtu)?);
            }
            (Phase::Request2 | Phase::Request, Datagram::Request2 { server, client }) => {
                if server != self.local
                    || mtu != self.tx.mtu
                    || self.client.is_some_and(|id| id != client)
                {
                    return Err(SessionError::Mismatch);
                }
                self.client = Some(client);
                out.replies.push(
                    Datagram::Reply2 {
                        server: self.server,
                        client: self.peer,
                    }
                    .encode_with_mtu(mtu)?,
                );
                self.phase = Phase::Request;
            }
            (Phase::Incoming | Phase::Connected | Phase::Closing, Datagram::Request2 { .. }) => {
                out.replies.push(
                    Datagram::Refused {
                        reason: Refusal::AlreadyConnected,
                        server: self.server,
                    }
                    .encode()?,
                );
            }
            (
                Phase::Incoming | Phase::Connected | Phase::Closing,
                feedback @ (Datagram::Ack(_) | Datagram::Acks(_) | Datagram::Nack(_)),
            ) => match feedback {
                Datagram::Ack(one) => self.tx.feedback(&[one], false)?,
                Datagram::Acks(list) => self.tx.feedback(&list, false)?,
                Datagram::Nack(list) => {
                    self.tx.feedback(&list, true)?;
                    out.replies.extend(self.tx.retry()?);
                }
                _ => return Err(SessionError::Unexpected),
            },
            (
                Phase::Request | Phase::Incoming | Phase::Connected | Phase::Closing,
                Datagram::Data {
                    sequence, records, ..
                },
            ) => {
                if payload.len() > self.tx.mtu.bytes() - 33 {
                    return Err(SessionError::Limit);
                }
                if self.phase == Phase::Request {
                    let [request] = records.as_slice() else {
                        return Err(SessionError::Unexpected);
                    };
                    if request.delivery != Delivery::Reliable(ReliableIndex(0))
                        || request.fragment.is_some()
                    {
                        return Err(SessionError::Unexpected);
                    }
                }
                out.replies.push(
                    Datagram::Ack(Ack {
                        first: sequence,
                        last: sequence,
                    })
                    .encode()?,
                );
                let mut gaps = Vec::new();
                let bodies = self.rx.receive(sequence, records, self.tx.now, &mut gaps)?;
                if !gaps.is_empty() {
                    out.replies.push(Datagram::Nack(gaps).encode()?);
                }
                for body in bodies {
                    if matches!(self.phase, Phase::Closed | Phase::Closing) {
                        break;
                    }
                    self.deliver(body, now, &mut out)?;
                }
                if self.phase == Phase::Connected {
                    self.deadline = self.tx.now.saturating_add(Duration::from_secs(30));
                }
            }
            _ => return Err(SessionError::Unexpected),
        }
        Ok(out)
    }

    /// Dispatches a complete `body` after reassembly and ordering. Appends
    /// replies stamped with `now` and released application messages to `out`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent handshake fields, invalid controls or premature
    /// application data. Any failure invalidates this session and its output.
    fn deliver(
        &mut self,
        body: Vec<u8>,
        now: [u8; 8],
        out: &mut Outcome,
    ) -> Result<(), SessionError> {
        if matches!(body.as_slice(), [0x86, _, _, ..]) {
            if self.phase != Phase::Connected {
                return Err(SessionError::Unexpected);
            }
            out.messages.push(body);
            return Ok(());
        }
        match (self.phase, Control::decode(&body)?) {
            (
                Phase::Request,
                request @ (Control::Request { .. } | Control::PasswordRequest { .. }),
            ) => {
                let (client, time, password) = match request {
                    Control::Request { client, time } => (client, time, Vec::new()),
                    Control::PasswordRequest {
                        client,
                        time,
                        password,
                    } => (client, time, password),
                    _ => return Err(SessionError::Unexpected),
                };
                if Some(client) != self.client {
                    return Err(SessionError::Mismatch);
                }
                if password != self.password {
                    out.replies
                        .extend(self.tx.reliable(&Control::InvalidPassword.encode(), None)?);
                    self.closing();
                    return Ok(());
                }
                self.password.fill(0);
                let accept = Control::Accepted {
                    client: self.peer,
                    index: self.system_index,
                    addresses: self.addresses,
                    echo: time,
                    time: now,
                };
                out.replies
                    .extend(self.tx.reliable(&accept.encode(), Some(Channel(0)))?);
                self.echo = Some(now);
                self.phase = Phase::Incoming;
            }
            (Phase::Incoming, Control::Incoming { server, echo, .. }) => {
                if server != self.local || Some(echo) != self.echo {
                    return Err(SessionError::Mismatch);
                }
                self.phase = Phase::Connected;
            }
            (Phase::Connected, Control::Ping(echo)) => {
                out.replies.extend(self.tx.send(
                    &Control::Pong { echo, time: now }.encode(),
                    Mode::Unreliable,
                    None,
                )?);
            }
            (Phase::Connected, Control::Pong { echo, .. }) => {
                if self.ping == Some(echo) {
                    self.ping = None;
                    self.tx
                        .latency
                        .observe(self.tx.now.saturating_sub(self.last_ping));
                }
            }
            (Phase::Connected, Control::VoiceRequest(_)) => out.messages.push(body),
            // Voice is disabled. A channel close still receives the normal
            // transport ACK and must leave the game connection intact.
            (Phase::Connected, Control::VoiceClose) => {}
            (Phase::Connected, Control::Disconnect) => self.phase = Phase::Closed,
            _ => return Err(SessionError::Unexpected),
        }
        Ok(())
    }
}
