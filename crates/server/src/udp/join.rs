//! Ordered profile scan, immediate queue admission and first character commit.
use super::auth::Gate;
use crate::{
    accounts::PlayerId,
    bootstrap::Content,
    profiles::{Answer, Job, NewPlayer},
};
use net::{Session, SessionError};
use protocol::{
    character,
    create::CreatePlayer,
    loading::{Resource, Service},
    login::{ClientMessage, PlayerSlot},
    profile::Reply,
    raknet::Channel,
    terrain,
};
use std::collections::VecDeque;
use tokio::sync::oneshot;

/// Only one stage can own a database reply at any given time.
#[derive(Default)]
enum Stage {
    /// First profile request after ConnectionDetails.
    #[default]
    Primary,
    /// Waiting on the authenticated player's database operation.
    Storage(
        /// A channel that belongs exclusively to this session.
        oneshot::Receiver<Answer>,
    ),
    /// A living slot zero requires a terminating response for slot one.
    End,
    /// No more local player slots. The editor may stay open indefinitely.
    Queue,
    /// Shared resource chain after immediate queue admission.
    Loading(
        /// Next resource requested by the client.
        Resource,
    ),
    /// Map metadata and chunk lists, prior to creation or direct resume.
    Terrain,
    /// The new character is durable and has been returned to its creator.
    Created,
    /// Loading has finished. Further simulation packets are outside this phase.
    Done,
}

/// Single-owner player loading state, separate from RakNet retransmission.
#[derive(Default)]
pub(super) struct Join {
    /// Current game stage.
    stage: Stage,
    /// Pending complete messages, bounded per timer interval.
    inbox: VecDeque<Vec<u8>>,
    /// A saved primary character prevents another CreatePlayer.
    returning: bool,
    /// At least one chunk list has been requested.
    terrain: bool,
}

/// Bounded transitions for an authenticated player.
impl Join {
    /// Accepts one deframed `body` for processing on the next timer pass.
    ///
    /// # Errors
    ///
    /// Rejects a repeated Login, unexpected first request or exhausted queue.
    pub(super) fn receive(&mut self, body: &[u8]) -> Result<(), SessionError> {
        if self.inbox.len() >= 16 || body.len() > 16384 {
            return Err(SessionError::Limit);
        }
        if body.starts_with(&[0x86, 0, 1])
            || matches!(self.stage, Stage::Primary)
                && (!self.inbox.is_empty()
                    || ClientMessage::decode(body)
                        != Ok(ClientMessage::LoadPlayerProfile(PlayerSlot(0))))
        {
            return Err(SessionError::Unexpected);
        }
        self.inbox.push_back(body.to_vec());
        Ok(())
    }

    /// Schedules a lookup or a `create` operation for `player` in `content` via `gate`.
    ///
    /// # Errors
    ///
    /// Propagates queue exhaustion without changing the current stage.
    fn submit(
        &mut self,
        gate: &Gate,
        player: PlayerId,
        content: &Content,
        create: Option<NewPlayer>,
    ) -> Result<(), SessionError> {
        let (result, receiver) = oneshot::channel();
        gate.profile(Job {
            player,
            reset_id: content.reset_id,
            create,
            result,
        })?;
        self.stage = Stage::Storage(receiver);
        Ok(())
    }

    /// Advances database work and game requests for `player` through `gate`.
    ///
    /// Uses immutable `content` and appends responses from `session` to `out`.
    /// No disk access occurs on the socket thread. A reserve of 44 reliable
    /// datagrams accommodates the largest resource burst at the minimum MTU.
    ///
    /// # Errors
    ///
    /// Propagates malformed input, missing database replies and transport errors.
    pub(super) fn poll(
        &mut self,
        gate: &Gate,
        player: PlayerId,
        content: &Content,
        session: &mut Session,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<(), SessionError> {
        if let Stage::Storage(receiver) = &mut self.stage {
            if session.pending_count() != 0 {
                return Ok(());
            }
            let answer = match receiver.try_recv() {
                Ok(value) => value,
                Err(oneshot::error::TryRecvError::Empty) => return Ok(()),
                Err(oneshot::error::TryRecvError::Closed) => return Err(SessionError::Unexpected),
            };
            let packet = match answer {
                Answer::Profile { packet, present } => {
                    self.returning = present;
                    self.stage = if present { Stage::End } else { Stage::Queue };
                    tracing::debug!(present, "primary character lookup completed");
                    packet
                }
                Answer::Created(packet) => {
                    self.stage = Stage::Created;
                    tracing::info!(player_id = player.0, "returning newly saved character");
                    packet
                }
            };
            out.extend(session.send(&packet, Some(Channel(0)))?);
        }
        while session.pending_count() < 20 {
            let Some(body) = self.inbox.pop_front() else {
                break;
            };
            match self.stage {
                Stage::Primary => {
                    self.submit(gate, player, content, None)?;
                    break;
                }
                Stage::End
                    if ClientMessage::decode(&body)
                        == Ok(ClientMessage::LoadPlayerProfile(PlayerSlot(1))) =>
                {
                    let absent = Reply::Absent(PlayerSlot(1))
                        .encode()
                        .map_err(|_| SessionError::Unexpected)?;
                    out.extend(session.send(&absent, Some(Channel(0)))?);
                    self.stage = Stage::Queue;
                }
                Stage::Queue
                    if ClientMessage::decode(&body) == Ok(ClientMessage::LoginQueueRequest) =>
                {
                    let allow = Reply::Immediate
                        .encode()
                        .map_err(|_| SessionError::Unexpected)?;
                    out.extend(session.send(&allow, Some(Channel(0)))?);
                    self.stage = Stage::Loading(Resource::Outfits);
                    tracing::info!(
                        player_id = player.0,
                        returning = self.returning,
                        "player admitted to world loading"
                    );
                }
                Stage::Loading(expected) if Resource::decode(&body) == Ok(expected) => {
                    for packet in content.resources.replies(expected) {
                        out.extend(session.send(packet, None)?);
                    }
                    self.stage = expected.next().map_or(Stage::Terrain, Stage::Loading);
                    tracing::debug!(resource=?expected,"loading resource sent");
                }
                Stage::Terrain
                    if !self.returning && self.terrain && body.starts_with(&[0x86, 0, 5]) =>
                {
                    let new = create(&body, content)?;
                    self.submit(gate, player, content, Some(new))?;
                    break;
                }
                Stage::Terrain | Stage::Created => {
                    self.map(&body, content, session, out)?;
                }
                Stage::Done => {
                    tracing::debug!("world simulation unavailable after loading");
                    out.extend(session.kick()?);
                    break;
                }
                _ => return Err(SessionError::Unexpected),
            }
        }
        Ok(())
    }

    /// Processes a map or completion `body` from `session` against `content`.
    ///
    /// Replies go to `out`, including the final ordered queue acknowledgment.
    ///
    /// # Errors
    ///
    /// Rejects invalid map packets, early completion or transport failures.
    fn map(
        &mut self,
        body: &[u8],
        content: &Content,
        session: &mut Session,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<(), SessionError> {
        if let Ok(service) = Service::decode(body) {
            let response = match service {
                Service::Radio => &content.station,
                Service::Fishing => &content.fishing,
            };
            out.extend(session.send(response, None)?);
        } else if Resource::decode(body) == Ok(Resource::Visited) {
            for packet in content.resources.replies(Resource::Visited) {
                out.extend(session.send(packet, None)?);
            }
        } else {
            let request = terrain::Request::decode(body).map_err(|_| SessionError::Unexpected)?;
            if request.done() {
                if !self.terrain || !(self.returning || matches!(self.stage, Stage::Created)) {
                    return Err(SessionError::Unexpected);
                }
                self.stage = Stage::Done;
                tracing::info!(returning = self.returning, "client completed loading");
            }
            if request.chunks() && !self.terrain {
                self.terrain = true;
                tracing::debug!("client requested initial map chunks");
            }
            if let Some(reply) = request.reply() {
                out.extend(session.send(&reply, request.done().then_some(Channel(0)))?);
            }
        }
        Ok(())
    }
}

/// Generates a primary player from editor `body` and server-owned `content`.
///
/// # Errors
///
/// Rejects malformed requests, unavailable regions and invalid definitions.
fn create(body: &[u8], content: &Content) -> Result<NewPlayer, SessionError> {
    use std::hash::{BuildHasher, RandomState};
    let request = CreatePlayer::decode(body).map_err(|error| {
        tracing::debug!(%error,"invalid character submission");
        SessionError::Unexpected
    })?;
    let random = RandomState::new().hash_one(request.region);
    let choice = usize::try_from(random % 65536).map_err(|_| SessionError::Limit)?;
    let position = world::spawn(&content.spawns, request.region, request.profession, choice)
        .ok_or(SessionError::Unexpected)?;
    if !content
        .definitions
        .professions
        .contains_key(request.profession)
    {
        tracing::debug!("unsupported starting profession");
        return Err(SessionError::Unexpected);
    }
    if request
        .traits
        .iter()
        .any(|id| !content.definitions.traits.contains_key(*id))
    {
        tracing::debug!("unsupported starting traits");
        return Err(SessionError::Unexpected);
    }
    let bytes = character::initial(&request, position, &content.definitions).map_err(|error| {
        tracing::debug!(
            ?error,
            unsupported_items = request
                .worn
                .iter()
                .filter(|item| !content.definitions.clothing.contains_key(item.kind))
                .count(),
            "invalid starting equipment or player state"
        );
        SessionError::Unexpected
    })?;
    Ok(NewPlayer { position, bytes })
}
