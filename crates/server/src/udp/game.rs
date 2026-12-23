//! Bounded handoff between the UDP owner and the single simulation owner.
//!
//! Joining reserves the capacity for the corresponding leave command.
//! Dropping a peer can therefore release its character without awaiting I/O.

use super::auth::Work;
use super::replication::{Hub, Presence, Viewer};
use net::SessionError;
use protocol::{
    connected::{Appearance, OnlineId},
    movement,
};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior};
use world::simulation::{AdmissionError, Player, PlayerId, SessionId, Simulation};

/// Real time between world updates, independent of the UDP polling interval.
const STEP: Duration = Duration::from_millis(50);
/// Ten in-game minutes at the current sixteen-fold clock speed.
const CLIMATE_INTERVAL: Duration = Duration::from_millis(600_000 / 16);

/// Returns whether active time advanced from `previous` to `elapsed` across a climate boundary.
///
/// A delayed tick publishes only the latest snapshot, even after several missed periods.
fn climate_due(previous: Duration, elapsed: Duration) -> bool {
    elapsed.as_millis() / CLIMATE_INTERVAL.as_millis()
        != previous.as_millis() / CLIMATE_INTERVAL.as_millis()
}

/// Maximum membership changes applied during one update.
const COMMAND_BUDGET: usize = 256;
/// Maximum interval between attempts to save moving characters.
const SAVE_INTERVAL: Duration = Duration::from_secs(5);

/// One observed location tagged with its authenticated session.
struct Motion {
    /// Persistent account identity.
    id: PlayerId,
    /// Current connection generation.
    session: SessionId,
    /// Most recent decoded coordinates, if any, awaiting world validation.
    position: Option<[f32; 3]>,
    /// Validated on-foot animation for this exact position, when available.
    sample: Option<movement::Motion>,
}

/// One membership transition owned by the simulation after submission.
enum Command {
    /// Validate and register one saved character on the next tick.
    Enter {
        /// Permanent identity established by authentication.
        id: PlayerId,
        /// Server-selected position, generation and negotiated view.
        player: Player,
        /// Returns elapsed world time or the reason admission failed.
        result: oneshot::Sender<Result<Duration, AdmissionError>>,
    },
    /// Expose a character only after the client acknowledges local entry.
    Publish {
        /// Persistent account that must still own the generation.
        id: PlayerId,
        /// Connection generation admitted by the simulation.
        session: SessionId,
        /// Public character data and bounded observer mailbox.
        presence: Box<Presence>,
    },
    /// Ask for current public data after the client loads a neighbor's square.
    Refresh {
        /// Observer requesting an introduction.
        observer: SessionId,
        /// Exact generation resolved by the observer's subscription.
        subject: SessionId,
    },
    /// Submit a sample for validation without any database I/O.
    Move(
        /// Position reported by an admitted character.
        Motion,
    ),
    /// Retire the matching generation after processing the final sample.
    Leave {
        /// Includes movement received after the last network timer pass.
        motion: Motion,
        /// Releases a reconnect once the final write precedes its profile read.
        queued: Option<oneshot::Sender<()>>,
    },
}

/// Nonblocking handle held by the UDP loop.
pub(super) struct Game {
    /// Immutable registry shared with the single simulation owner.
    pub(super) events: Arc<crate::events::EventManager>,
    /// Counts unused admission pairs independently from queued updates.
    vacancies: Arc<tokio::sync::Semaphore>,
    /// Optional traffic cannot consume a join or departure reservation.
    actions: mpsc::Sender<(SessionId, Vec<u8>)>,
    /// Both directions of the membership lifecycle share this bounded FIFO.
    commands: mpsc::Sender<Command>,
    /// Common monotonic origin for client clock replies.
    origin: Instant,
}

/// Exclusive owner of mutable world state and the receive side of the FIFO.
pub(super) struct Loop {
    /// Bounded independent input for confirmed player services.
    actions: mpsc::Receiver<(SessionId, Vec<u8>)>,
    /// Deterministic state without networking, storage or runtime dependencies.
    simulation: Simulation,
    /// Interest management and latest accepted reports for confirmed players.
    hub: Hub,
    /// Events awaiting the next world step.
    commands: mpsc::Receiver<Command>,
    /// Latest validated change per account since the last queued checkpoint.
    dirty: HashMap<PlayerId, [f32; 3]>,
    /// Departures waiting for a position write to enter the worker FIFO.
    departures: Vec<oneshot::Sender<()>>,
    /// Time left until the next regular checkpoint.
    until_save: Duration,
}

/// A pending or active session's reservation in the simulation.
pub(super) struct Membership {
    /// Returning the permit on drop restores two reserved admission places.
    _slot: tokio::sync::OwnedSemaphorePermit,
    /// Permanent account identity.
    id: PlayerId,
    /// Protects a reconnect from stale cleanup.
    session: SessionId,
    /// Capacity held from admission through peer teardown.
    leave: Option<mpsc::OwnedPermit<Command>>,
    /// Consumed exactly once when the owner completes the join.
    result: oneshot::Receiver<Result<Duration, AdmissionError>>,
    /// Coalesced input, retained through congestion or disconnect.
    latest: Option<[f32; 3]>,
    /// Rendering data coalesced together with the location.
    sample: Option<movement::Motion>,
    /// Chunk grid width from the validated primary PlayerConnect.
    width: u8,
}

/// Network-side operations that never wait for the next tick.
impl Game {
    /// Returns the producer and sole tick owner for `capacity` simultaneous players.
    ///
    /// # Panics
    ///
    /// Requires a validated positive capacity whose double fits a Tokio channel.
    pub(super) fn channel(capacity: usize) -> (Self, Loop) {
        let (commands, receiver) = mpsc::channel(capacity * 2);
        let (actions, inbox) = mpsc::channel((capacity * 2).max(16));
        let hub = Hub::default();
        (
            Self {
                events: hub.events.clone(),
                vacancies: Arc::new(tokio::sync::Semaphore::new(capacity)),
                actions,
                commands,
                origin: Instant::now(),
            },
            Loop {
                actions: inbox,
                simulation: Simulation::new(capacity),
                hub,
                commands: receiver,
                dirty: HashMap::new(),
                departures: Vec::new(),
                until_save: SAVE_INTERVAL,
            },
        )
    }

    /// Forwards a bounded batch of buffered `requests` for `session`.
    ///
    /// Backpressure leaves the oldest request at the front for the next poll.
    ///
    /// # Errors
    ///
    /// Reports shutdown of the simulation owner.
    pub(super) fn actions(
        &self,
        session: SessionId,
        requests: &mut std::collections::VecDeque<Vec<u8>>,
    ) -> Result<(), SessionError> {
        for _ in 0..requests.len().min(4) {
            match self.actions.try_reserve() {
                Ok(permit) => {
                    if let Some(body) = requests.pop_front() {
                        permit.send((session, body));
                    }
                }
                Err(mpsc::error::TrySendError::Full(_)) => break,
                Err(mpsc::error::TrySendError::Closed(_)) => return Err(SessionError::Limit),
            }
        }
        Ok(())
    }

    /// Returns nanoseconds since server startup, saturating at the signed wire limit.
    pub(super) fn nanos(&self) -> i64 {
        i64::try_from(self.origin.elapsed().as_nanos()).unwrap_or(i64::MAX)
    }

    /// Leaves two slots per unused membership for admission and its departure.
    ///
    /// Only the UDP owner submits work. The tick can only increase available
    /// queue space between this check and the following nonblocking send.
    fn spare(&self) -> bool {
        self.commands.capacity() > self.vacancies.available_permits() * 2
    }

    /// Offers a refresh for `subject` on behalf of `observer`.
    ///
    /// Returns false on saturation so the viewer can retry on its next pass.
    ///
    /// # Errors
    ///
    /// Reports an unavailable tick owner.
    pub(super) fn refresh(
        &self,
        observer: SessionId,
        subject: SessionId,
    ) -> Result<bool, SessionError> {
        if !self.spare() {
            return Ok(false);
        }
        match self
            .commands
            .try_send(Command::Refresh { observer, subject })
        {
            Ok(()) => Ok(true),
            Err(mpsc::error::TrySendError::Full(_)) => Ok(false),
            Err(mpsc::error::TrySendError::Closed(_)) => Err(SessionError::Unexpected),
        }
    }

    /// Queues `player` under `id` and returns a guard that owns its cleanup.
    ///
    /// # Errors
    ///
    /// Returns a local limit error without admitting a player when the queue
    /// cannot hold both events or the simulation has stopped.
    pub(super) fn enter(&self, id: PlayerId, player: Player) -> Result<Membership, SessionError> {
        let slot = self
            .vacancies
            .clone()
            .try_acquire_owned()
            .map_err(|_| SessionError::Limit)?;
        let leave = self
            .commands
            .clone()
            .try_reserve_owned()
            .map_err(|_| SessionError::Limit)?;
        let (result, receiver) = oneshot::channel();
        self.commands
            .try_send(Command::Enter { id, player, result })
            .map_err(|_| SessionError::Limit)?;
        Ok(Membership {
            _slot: slot,
            id,
            session: player.session,
            leave: Some(leave),
            result: receiver,
            latest: None,
            sample: None,
            width: player.width,
        })
    }
}

/// A membership becomes visible to the client only after the owner accepts it.
impl Membership {
    /// Coalesces the latest decoded `position` until the next handoff.
    pub(super) fn report(&mut self, position: [f32; 3]) {
        self.latest = Some(position);
        self.sample = None;
    }

    /// Keeps the most recent complete `sample` for the tick's position check.
    pub(super) fn animate(&mut self, sample: movement::Motion) {
        self.report(sample.position());
        self.sample = Some(sample);
    }

    /// Registers `online_id`, `username` and the public `appearance` with `game`.
    ///
    /// Takes the appearance and `inventory` only on success. Returns the observer endpoint,
    /// or no endpoint when the bounded queue needs another tick to drain.
    ///
    /// # Errors
    ///
    /// Rejects a missing character or a simulation that has stopped.
    pub(super) fn publish(
        &self,
        game: &Game,
        online_id: OnlineId,
        username: &str,
        appearance: &mut Option<Appearance>,
        inventory: &mut Option<protocol::character::Inventory>,
    ) -> Result<Option<Viewer>, SessionError> {
        if !game.spare() {
            return Ok(None);
        }
        let permit = match game.commands.try_reserve() {
            Ok(permit) => permit,
            Err(mpsc::error::TrySendError::Full(())) => return Ok(None),
            Err(mpsc::error::TrySendError::Closed(())) => return Err(SessionError::Unexpected),
        };
        let (mut presence, viewer) = Presence::pair(
            online_id,
            username,
            self.width,
            appearance.take().ok_or(SessionError::Mismatch)?,
            game.commands.max_capacity(),
        );
        presence.inventory = Some((self.id, inventory.take().ok_or(SessionError::Mismatch)?));
        permit.send(Command::Publish {
            id: self.id,
            session: self.session,
            presence: Box::new(presence),
        });
        Ok(Some(viewer))
    }

    /// Takes the pending location together with the identity that supplied it.
    fn motion(&mut self) -> Motion {
        Motion {
            id: self.id,
            session: self.session,
            position: self.latest.take(),
            sample: self.sample.take(),
        }
    }

    /// Offers a pending report to `game`, retaining it if the queue is full.
    ///
    /// # Errors
    ///
    /// Rejects movement if the simulation task has stopped.
    pub(super) fn submit(&mut self, game: &Game) -> Result<(), SessionError> {
        if self.latest.is_some() && game.spare() {
            match game.commands.try_reserve() {
                Ok(permit) => permit.send(Command::Move(self.motion())),
                Err(mpsc::error::TrySendError::Full(())) => {}
                Err(mpsc::error::TrySendError::Closed(())) => return Err(SessionError::Unexpected),
            }
        }
        Ok(())
    }

    /// Releases the character and returns a signal ordering its next profile read.
    pub(super) fn finish(&mut self) -> oneshot::Receiver<()> {
        let (queued, receiver) = oneshot::channel();
        if let Some(permit) = self.leave.take() {
            permit.send(Command::Leave {
                motion: self.motion(),
                queued: Some(queued),
            });
        }
        receiver
    }

    /// Returns elapsed time at admission, or `None` while the tick is pending.
    ///
    /// # Errors
    ///
    /// Fails if the tick owner rejected the player, stopped, or was polled twice after admission.
    pub(super) fn poll(&mut self) -> Result<Option<Duration>, SessionError> {
        match self.result.try_recv() {
            Ok(Ok(elapsed)) => Ok(Some(elapsed)),
            Err(oneshot::error::TryRecvError::Empty) => Ok(None),
            Ok(Err(_)) | Err(oneshot::error::TryRecvError::Closed) => Err(SessionError::Unexpected),
        }
    }
}

/// Covers disconnects, protocol errors, shutdown and cancellation before admission.
impl Drop for Membership {
    /// Releases the matching generation without waiting for channel capacity.
    fn drop(&mut self) {
        if let Some(permit) = self.leave.take() {
            permit.send(Command::Leave {
                motion: self.motion(),
                queued: None,
            });
        }
    }
}

/// The loop has one owner even if the Tokio scheduler changes worker threads.
impl Loop {
    /// Installs the validated `directory` before the first admission.
    pub(super) fn restore_factions(&mut self, directory: super::replication::factions::Directory) {
        self.hub.factions = directory;
    }
    /// Restores floor `drops`, object `slots` and the sparse carton `layout`.
    ///
    /// Shares the active `definitions` with the tick before the first admission.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent or unencodable containers before the loop starts.
    pub(super) fn restore(
        &mut self,
        drops: Vec<(crate::profiles::FloorDrop, protocol::character::Clothing)>,
        slots: Vec<crate::profiles::Stationary>,
        layout: world::furniture::Layout,
        definitions: Arc<protocol::character::Definitions>,
    ) -> anyhow::Result<()> {
        self.hub.restore(drops);
        self.hub.restore_stations(slots)?;
        self.hub.restore_cartons(layout, definitions)?;
        Ok(())
    }
    /// Validates `motion` and remembers only changes approved by the simulation.
    fn update(&mut self, motion: Motion) {
        let Motion {
            id,
            session,
            position,
            sample,
        } = motion;
        if let Some(position) = position {
            if self.simulation.update_position(id, session, position) {
                self.dirty.insert(id, position);
            } else if self.simulation.position(id, session) != Some(position) {
                tracing::trace!(player_id = id.0, "discarded implausible or stale movement");
                return;
            }
            if let Some(sample) = sample {
                self.hub.update(session, sample);
            }
        }
    }

    /// Sends one batch for `reset_id` to `jobs` on departure or every five seconds.
    ///
    /// Saturation leaves both positions and reconnect signals pending for the next tick.
    ///
    /// # Errors
    ///
    /// Reports an account worker that stopped before the checkpoint.
    fn flush(&mut self, jobs: &mpsc::Sender<Work>, reset_id: i32) -> anyhow::Result<()> {
        if !self.until_save.is_zero() && self.departures.is_empty() {
            return Ok(());
        }
        if !self.dirty.is_empty() {
            let permit = match jobs.try_reserve() {
                Ok(permit) => permit,
                Err(mpsc::error::TrySendError::Full(())) => return Ok(()),
                Err(mpsc::error::TrySendError::Closed(())) => {
                    anyhow::bail!("position worker stopped")
                }
            };
            permit.send(Work::Positions {
                reset_id,
                positions: std::mem::take(&mut self.dirty),
            });
        }
        self.until_save = SAVE_INTERVAL;
        for queued in self.departures.drain(..) {
            // Listener shutdown drops receivers after releasing the session.
            if queued.send(()).is_err() {
                tracing::trace!("position queued after listener shutdown");
            }
        }
        Ok(())
    }

    /// Advances by `delta` and applies a bounded batch. Returns false once
    /// every sender has gone away and the command queue has drained.
    fn step(&mut self, delta: Duration) -> bool {
        let previous = self.simulation.elapsed();
        self.simulation.advance(delta);
        self.until_save = self.until_save.saturating_sub(delta);
        for _ in 0..COMMAND_BUDGET {
            match self.commands.try_recv() {
                Ok(Command::Enter { id, player, result }) => {
                    if result.is_closed() {
                        continue;
                    }
                    let decision = self
                        .simulation
                        .enter(id, player)
                        .map(|()| self.simulation.elapsed());
                    if let Err(Ok(_)) = result.send(decision) {
                        self.simulation.leave(id, player.session);
                    }
                }
                Ok(Command::Publish {
                    id,
                    session,
                    presence,
                }) => {
                    if let Some(position) = self.simulation.position(id, session) {
                        self.hub.enter(session, position, *presence);
                    }
                }
                Ok(Command::Refresh { observer, subject }) => self.hub.refresh(observer, subject),
                Ok(Command::Move(motion)) => self.update(motion),
                Ok(Command::Leave { motion, queued }) => {
                    let (id, session) = (motion.id, motion.session);
                    self.update(motion);
                    if self.simulation.leave(id, session) {
                        self.hub.leave(session);
                    }
                    self.until_save = Duration::ZERO;
                    if let Some(queued) = queued {
                        self.departures.push(queued);
                    }
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return false,
            }
        }
        let elapsed = self.simulation.elapsed();
        if elapsed.as_secs() / 10 != previous.as_secs() / 10 {
            self.hub.clock(elapsed);
        }
        if climate_due(previous, elapsed) {
            self.hub.climate(elapsed);
        }
        for _ in 0..COMMAND_BUDGET {
            let Ok((session, body)) = self.actions.try_recv() else {
                break;
            };
            if let Err(error) = self.hub.dispatch(session, &body) {
                self.hub.decline_transfer(session, &body);
                tracing::trace!(
                    client_id = session.0,
                    packet_id = body
                        .get(1..3)
                        .and_then(|b| b.try_into().ok())
                        .map(u16::from_be_bytes),
                    ?error,
                    length = body.len(),
                    "player request rejected"
                );
            }
        }
        true
    }

    /// Runs at 20 Hz, sending changed positions for `reset_id` through `jobs`.
    ///
    /// A delayed wake advances measured time once, avoiding unbounded catch-up work.
    /// Once the listener and all membership guards are gone, only the final
    /// drain can wait for storage queue space.
    ///
    /// # Errors
    ///
    /// Returns an error if the database worker stops before the last save.
    pub(super) async fn run(
        mut self,
        jobs: mpsc::Sender<Work>,
        reset_id: i32,
    ) -> anyhow::Result<()> {
        let mut timer = tokio::time::interval(STEP);
        timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut last = Instant::now();
        loop {
            timer.tick().await;
            let now = Instant::now();
            if !self.step(now.saturating_duration_since(last)) {
                self.hub.drain_factions().await;
                self.hub.drain_items().await;
                if !self.dirty.is_empty() {
                    jobs.send(Work::Positions {
                        reset_id,
                        positions: self.dirty,
                    })
                    .await
                    .map_err(|_| anyhow::anyhow!("could not queue final positions"))?;
                }
                return Ok(());
            }
            self.hub.settle(&jobs, reset_id, self.simulation.elapsed());
            self.hub.settle_factions(&jobs, reset_id);
            self.flush(&jobs, reset_id)?;
            last = now;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/udp/game.rs"]
mod tests;
