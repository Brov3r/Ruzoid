//! Notify entered clients only after world ownership and the SQLite worker have drained.

use super::*;
use net::{Mode, ReceiptId};
use protocol::reference::{self, Direction};

/// Distinct from admission and all per-player introduction receipt numbers.
const QUIT: ReceiptId = ReceiptId(u64::MAX);

/// Transport-only state, with no membership or database producer keeping the tick alive.
struct Transport {
    /// Live send sequence, acknowledgments and retransmission timers.
    session: Session,
    /// Original monotonic origin for RakNet.
    started: Instant,
}

/// The socket and the entered players waiting for the result of the final checkpoint.
pub(super) struct Closing {
    /// Bound listener kept open until the last disconnect.
    socket: UdpSocket,
    /// No new connections can join this set.
    peers: HashMap<SocketAddrV4, Transport>,
}

/// Owns the final bounded ACK window after all writes have drained.
impl Closing {
    /// Releases the world memberships of confirmed sessions on `listener` and retains `socket`.
    ///
    /// The caller disconnects all other peers immediately and drops the listener
    /// before awaiting either owner. No commands can be submitted from this point.
    pub(super) fn detach(listener: &mut Listener, socket: UdpSocket) -> Self {
        let entered: Vec<_> = listener
            .peers
            .iter()
            .filter_map(|(&address, peer)| {
                let Admission::Authorized { transfer, .. } = &peer.admission else {
                    return None;
                };
                (peer.session.phase() == Phase::Connected
                    && matches!(
                        transfer.join.entry,
                        entry::Entry::InWorld { visit: None, .. }
                    ))
                .then_some(address)
            })
            .collect();
        let mut peers = HashMap::with_capacity(entered.len());
        for address in entered {
            if let Some(peer) = listener.remove(address, "server shutdown") {
                peers.insert(
                    address,
                    Transport {
                        session: peer.session,
                        started: peer.started,
                    },
                );
            }
        }
        Self { socket, peers }
    }

    /// Returns the original socket for releasing unconfirmed connections.
    pub(super) fn socket(&self) -> &UdpSocket {
        &self.socket
    }

    /// Sends the successful-save message only if `saved` and waits for ACKs for at most two seconds.
    ///
    /// # Errors
    ///
    /// Returns invalid message encoding or a socket-wide failure. A slow or
    /// disconnected transport cannot delay another player's initial notification.
    pub(super) async fn finish(mut self, saved: bool) -> anyhow::Result<()> {
        let sessions = self.peers.len();
        if saved && sessions != 0 {
            let body = reference::encode(108, Direction::Server, &[])?;
            let mut waiting = std::collections::HashSet::with_capacity(sessions);
            for (&address, peer) in &mut self.peers {
                match peer.session.send_with(&body, Mode::Reliable, Some(QUIT)) {
                    Ok(packets) => {
                        send(&self.socket, address, packets).await?;
                        waiting.insert(address);
                    }
                    Err(error) => tracing::debug!(%error,"shutdown notice unavailable for peer"),
                }
            }
            let deadline = tokio::time::sleep(Duration::from_secs(2));
            tokio::pin!(deadline);
            let mut timer = tokio::time::interval(Duration::from_millis(20));
            timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
            let mut buffer = vec![0; 65535];
            while !waiting.is_empty() {
                tokio::select! {
                    biased;
                    _=&mut deadline=>break,
                    _=timer.tick()=>{
                        for (&address,peer) in &mut self.peers {
                            if !waiting.contains(&address){continue;}
                            match peer.session.poll(peer.started.elapsed()) {
                                Ok(packets)=>send(&self.socket,address,packets).await?,
                                Err(error)=>{
                                    tracing::debug!(%error,"shutdown transport expired");
                                    waiting.remove(&address);
                                }
                            }
                        }
                    }
                    packet=self.socket.recv_from(&mut buffer)=>{
                        let (len,address)=match packet{
                            Ok((len,SocketAddr::V4(address))) if waiting.contains(&address)=>(len,address),
                            Ok(_)=>continue,
                            Err(error) if peer_error(&error)=>continue,
                            Err(error)=>return Err(error.into()),
                        };
                        let Some(input)=buffer.get(..len) else {continue;};
                        if !matches!(input,[0xa0|0xc0,..]){continue;}
                        let Some(peer)=self.peers.get_mut(&address) else {continue;};
                        match peer.session.receive_at(input,peer.started.elapsed()){
                            Ok(out)=>{
                                send(&self.socket,address,out.replies).await?;
                                if peer.session.take_receipts().iter().any(|receipt|receipt.id==QUIT && receipt.delivered){
                                    waiting.remove(&address);
                                }
                            }
                            Err(error)=>{
                                tracing::debug!(%error,"shutdown feedback rejected");
                                waiting.remove(&address);
                            }
                        }
                    }
                }
            }
            if !waiting.is_empty() {
                tracing::debug!(
                    unconfirmed = waiting.len(),
                    "shutdown notice deadline reached"
                );
            }
        }
        for (address, mut peer) in self.peers {
            match peer.session.kick() {
                Ok(packets) => send(&self.socket, address, packets).await?,
                Err(error) => tracing::debug!(%error,"transport already unavailable at shutdown"),
            }
        }
        tracing::info!(sessions, saved, "UDP server stopped");
        Ok(())
    }
}

/// Sends terminal `packets` over `socket` to the detached `address`.
///
/// # Errors
///
/// Propagates listener-wide errors and partial writes. A peer can already be gone.
async fn send(
    socket: &UdpSocket,
    address: SocketAddrV4,
    packets: Vec<Vec<u8>>,
) -> anyhow::Result<()> {
    for packet in packets {
        match socket.send_to(&packet, address).await {
            Ok(length) => ensure!(length == packet.len(), "partial shutdown datagram"),
            Err(error) if peer_error(&error) => {
                tracing::debug!(%error,"peer left during shutdown");
                break;
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}
