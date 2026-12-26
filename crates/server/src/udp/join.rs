//! Ordered profile scan, immediate queue admission and first character commit.
use super::auth::Gate;
use super::entry::{Context, Entry};
use super::replication::{Rate, Viewer};
use crate::{
    accounts::PlayerId,
    bootstrap::Content,
    profiles::{Answer, Job, NewPlayer},
};
use net::{Session, SessionError};
use protocol::{
    character,
    connected::{Appearance, OnlineId},
    create::CreatePlayer,
    loading::{Resource, Service},
    login::{ClientMessage, PlayerSlot},
    movement::player_data_request,
    objects::DoorReport,
    profile::Reply,
    raknet::Channel,
    terrain,
};
use std::collections::VecDeque;
use tokio::sync::oneshot;

pub(super) mod bandage;
mod vitals;
pub(super) mod wound;

/// Overall health of an admitted survivor, shared with the medical inspection.
pub(super) use vitals::overall_health;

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
    /// Loading has finished. The entry handler owns all subsequent messages.
    Done,
}

/// Single-owner player loading state, separate from RakNet retransmission.
#[derive(Default)]
pub(super) struct Join {
    /// Current game stage.
    stage: Stage,
    /// Pending complete messages, bounded per timer interval.
    inbox: VecDeque<Vec<u8>>,
    /// Optional requests buffered separately from storage, entry and terrain.
    actions: VecDeque<Vec<u8>>,
    /// Bounds copies of appearance, equipment, command and tile sound requests.
    report_rate: Rate,
    /// Separate budget for unsupported envelopes after the local entry receipt.
    diagnostics: Rate,
    /// Earliest time to diagnose another report flood on this connection.
    report_warning: Option<tokio::time::Instant>,
    /// Session-local queue for private support tickets.
    tickets: super::tickets::Tickets,
    /// A saved primary character prevents another CreatePlayer.
    returning: bool,
    /// At least one chunk list has been requested.
    terrain: bool,
    /// Authoritative position from the committed primary profile or its initial creation.
    position: Option<[f32; 3]>,
    /// Public parts of the persisted survivor until publication to the world.
    appearance: Option<Appearance>,
    /// Trusted inventory accompanying this appearance until membership publication.
    inventory: Option<character::Inventory>,
    /// One verified private owner update awaiting the local introduction receipt.
    status: Option<vitals::Status>,
    /// Active neighbor subscriptions after local delivery confirmation.
    viewer: Option<Viewer>,
    /// World membership and the single outstanding ConnectedPlayer acknowledgment.
    pub(super) entry: Entry,
}

/// Bounded transitions for an authenticated player.
impl Join {
    /// Returns a stable diagnostic label without inspecting packet data.
    pub(super) fn progress(&self) -> &'static str {
        match self.stage {
            Stage::Primary | Stage::End => "profile",
            Stage::Storage(_) => "character_storage",
            Stage::Queue => "queue",
            Stage::Loading(_) => "resources",
            Stage::Terrain => "terrain_or_editor",
            Stage::Created => "character_created",
            Stage::Done => match &self.entry {
                Entry::Ready => "player_connect",
                Entry::Joining(_) => "world_admission",
                Entry::InWorld { visit: Some(_), .. } => "entry_ack",
                Entry::InWorld { visit: None, .. } => "in_world",
            },
        }
    }

    /// Reports whether the worker restored an existing primary character.
    pub(super) fn returning(&self) -> bool {
        self.returning
    }

    /// Queues a post-admission `body` only within the connection's copy budget.
    ///
    /// The simulation checks individual rates, ownership and values separately.
    /// Timed actions and their cancellation do not spend report permits.
    fn queue_action(&mut self, body: &[u8]) {
        if let [
            0x86,
            0,
            id @ (16..=19 | 23 | 24 | 113 | 134 | 152 | 173 | 183 | 199 | 209),
            ..,
        ] = body
            && !self.report_rate.admit(32)
        {
            let now = tokio::time::Instant::now();
            if self.report_warning.is_none_or(|next| now >= next) {
                self.report_warning = Some(now + std::time::Duration::from_secs(30));
                tracing::warn!(
                    packet_id = *id,
                    limit_per_second = 32,
                    "client report budget exceeded"
                );
            }
            return;
        }
        // Only a full ID 18 may need 32 garment records and a weapon trailer.
        let limit = if body.starts_with(&[0x86, 0, 18]) {
            7 + 32 * 230 + 8
        } else {
            2400
        };
        if self.actions.len() < 16 && body.len() <= limit {
            self.actions.push_back(body.to_vec());
        } else {
            tracing::trace!(length = body.len(), "ignored excessive player request");
        }
    }

    /// Accepts one deframed `body` for processing on the next timer pass.
    ///
    /// # Errors
    ///
    /// Rejects a repeated Login, unexpected first request or exhausted queue.
    pub(super) fn receive(&mut self, body: &[u8]) -> Result<(), SessionError> {
        if matches!(self.stage, Stage::Done) && !super::packets::client(body) {
            if let [0x86, hi, lo, ..] = body {
                tracing::trace!(
                    packet_id = u16::from_be_bytes([*hi, *lo]),
                    "declined non-client game envelope"
                );
                return Ok(());
            }
            return Err(SessionError::Unexpected);
        }
        if matches!(self.stage, Stage::Done)
            && let [0x86, 0, id @ (197 | 199), ..] = body
        {
            if *id == 199 {
                if matches!(self.entry, Entry::InWorld { visit: None, .. })
                    && matches!(body, [0x86, 0, 199, 2, _, _, 1, ..])
                    && matches!(body.len(), 139 | 164 | 190)
                {
                    self.queue_action(body);
                }
                return Ok(());
            }
            if !matches!(self.entry, Entry::InWorld { visit: None, .. }) {
                return Ok(());
            }
            if let Err(error) = DoorReport::decode(body)
                && protocol::objects::GarageReport::decode(body).is_err()
                && protocol::objects::WindowReport::decode_world(body).is_err()
            {
                tracing::trace!(%error, length = body.len(), "discarded unsupported object report");
                return Ok(());
            }
        }
        if matches!(self.stage, Stage::Done)
            && matches!(body, [0x86, 0, 198, ..])
            && (protocol::vehicles::ignition::start_command(body)
                || protocol::vehicles::stoplights::command(body).is_some()
                || protocol::vehicles::signals::headlights(body).is_some()
                || protocol::vehicles::heater::command(body).is_some()
                || protocol::vehicles::signals::horn(body).is_some())
        {
            if matches!(self.entry, Entry::InWorld { visit: None, .. }) {
                self.queue_action(body);
            }
            return Ok(());
        }
        if matches!(self.stage, Stage::Done)
            && matches!(body, [0x86, 0, 255, ..] | [0x86, 1, 1, ..])
        {
            return self.tickets.receive(&self.entry, body);
        }
        if matches!(self.stage, Stage::Done)
            && matches!(
                body,
                [
                    0x86,
                    0,
                    8 | 16..=19
                        | 23
                        | 24
                        | 33
                        | 35
                        | 36
                        | 37
                        | 38
                        | 68
                        | 71
                        | 72
                        | 77
                        | 78
                        | 79
                        | 81..=83
                        | 87
                        | 89
                        | 113
                        | 118
                        | 119
                        | 120
                        | 121
                        | 122
                        | 123
                        | 124
                        | 134
                        | 136
                        | 137
                        | 140
                        | 141
                        | 142
                        | 143
                        | 146
                        | 148
                        | 149
                        | 152
                        | 173
                        | 175
                        | 177
                        | 180
                        | 183
                        | 184
                        | 187
                        | 197
                        | 208
                        | 209
                        | 213
                        | 216
                        | 245..=252
                        | 254,
                    ..
                ] | [0x86, 1, 5..=10 | 16 | 18 | 37 | 41, ..]
            )
        {
            if matches!(body, [0x86, 0, 152, ..] if body.len() != 94)
                || matches!(body, [0x86, 0, 173, ..] if body.len() != 15)
            {
                tracing::trace!(length = body.len(), "ignored unsupported attack report");
                return Ok(());
            }
            if body.starts_with(&[0x86, 0, 134])
                && !matches!(self.entry, Entry::InWorld { visit: None, .. })
            {
                // The stock panel can mark nearby containers explored before
                // the entry receipt. Only the published tick owner can open one.
                if matches!(
                    protocol::objects::requested_container(body),
                    Ok(protocol::equipment::Container::Object { .. })
                ) && !self.actions.iter().any(|queued| queued == body)
                    && self.actions.len() < 8
                {
                    self.queue_action(body);
                }
                return Ok(());
            }
            if !matches!(self.entry, Entry::InWorld { visit: None, .. })
                && !matches!(body, [0x86, 0, 187 | 208 | 216, ..])
            {
                tracing::trace!("ignored player action before entry confirmation");
                return Ok(());
            }
            self.queue_action(body);
            return Ok(());
        }
        if matches!(self.stage, Stage::Done) && body.starts_with(&[0x86, 0, 15]) {
            let id = player_data_request(body).map_err(|_| SessionError::Unexpected)?;
            if let Some(viewer) = &mut self.viewer {
                viewer.request(id);
            }
            return Ok(());
        }
        if matches!(self.stage, Stage::Done) && matches!(body, [0x86, 0, 13 | 14, ..]) {
            self.entry.movement(body);
            return Ok(());
        }
        if matches!(self.stage, Stage::Done) && !self.entry.handles(body)? {
            if matches!(self.entry, Entry::InWorld { visit: None, .. }) {
                super::packets::inspect(body, &mut self.diagnostics);
            }
            return Ok(());
        }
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
                    if present {
                        let Reply::Present {
                            position,
                            character,
                            ..
                        } = Reply::decode(&packet).map_err(|_| SessionError::Unexpected)?
                        else {
                            return Err(SessionError::Mismatch);
                        };
                        self.prepare(position, character, content)?;
                    }
                    self.returning = present;
                    self.stage = if present { Stage::End } else { Stage::Queue };
                    tracing::debug!(present, "primary character lookup completed");
                    packet
                }
                Answer::Created(packet) => {
                    self.stage = Stage::Created;
                    tracing::debug!(player_id = player.0, "returning newly saved character");
                    packet
                }
            };
            out.extend(session.send(&packet, Some(Channel(0)))?);
        }
        while !matches!(self.stage, Stage::Done) && session.pending_count() < 20 {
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
                    tracing::debug!(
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
                    let (position, bytes) = create(&body, content)?;
                    self.prepare(position, &bytes, content)?;
                    let inventory = self.inventory.as_ref().ok_or(SessionError::Mismatch)?;
                    let new = NewPlayer::new(position, bytes, inventory);
                    self.submit(gate, player, content, Some(new))?;
                    break;
                }
                Stage::Terrain | Stage::Created => {
                    self.map(&body, content, session, out)?;
                }
                _ => return Err(SessionError::Unexpected),
            }
        }
        Ok(())
    }

    /// Processes joined traffic using authenticated `context` and the saved position.
    ///
    /// Appends replies for `session` to `out` without waiting on the tick or SQLite.
    ///
    /// # Errors
    ///
    /// Rejects missing characters, repeated entry, invalid requests and exhausted buffers.
    pub(super) fn play(
        &mut self,
        context: Context<'_>,
        session: &mut Session,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<(), SessionError> {
        if !matches!(self.stage, Stage::Done) {
            return Ok(());
        }
        let position = self.position.ok_or(SessionError::Unexpected)?;
        while session.pending_count() < 20 {
            let Some(body) = self.inbox.pop_front() else {
                break;
            };
            if matches!(body.as_slice(), [0x86, 0, 41 | 194, ..]) {
                self.map(&body, context.content, session, out)?;
            } else {
                self.entry
                    .receive(&body, &context, position, session, out)?;
                if body.starts_with(&[0x86, 0, 210]) && self.actions.len() < 16 {
                    self.actions.push_back(body);
                }
            }
        }
        let hours = self
            .inventory
            .as_ref()
            .map(character::Inventory::hours_survived);
        self.entry.poll(&context, position, hours, session, out)?;
        if self.viewer.is_none()
            && let Entry::InWorld {
                membership,
                visit: None,
            } = &self.entry
        {
            let id = OnlineId(i16::from(context.slot.0) * 4);
            self.viewer = membership.publish(
                context.game,
                id,
                context.username,
                &mut self.appearance,
                &mut self.inventory,
            )?;
            if self.viewer.is_some() {
                let status = self.status.take().ok_or(SessionError::Mismatch)?;
                for (channel, body) in status.messages(id)? {
                    out.extend(session.send(&body, Some(channel))?);
                }
            }
        }
        if let Some(viewer) = &mut self.viewer {
            self.tickets
                .poll(context.gate, context.player, session, out)?;
            context.game.actions(context.session, &mut self.actions)?;
            viewer.poll(context.game, context.session, session, out)?;
        }
        Ok(())
    }

    /// Retains the validated public appearance from `character` at `position`.
    ///
    /// Uses the same `content` definitions for creation and subsequent arrivals.
    ///
    /// # Errors
    ///
    /// Rejects a save incompatible with this world's character rules.
    fn prepare(
        &mut self,
        position: [f32; 3],
        character: &[u8],
        content: &Content,
    ) -> Result<(), SessionError> {
        let inventory = character::Inventory::from_character_checked(
            character,
            &content.definitions,
            |job, traits| content.editor.allows(job, traits),
        )
        .map_err(|error| {
            tracing::debug!(%error, "could not validate public character appearance");
            SessionError::Mismatch
        })?;
        let appearance = inventory.appearance().map_err(|_| SessionError::Mismatch)?;
        if overall_health(inventory.health()) <= 0.0 {
            tracing::debug!("inactive survivor in living primary slot");
            return Err(SessionError::Mismatch);
        }
        self.status = Some(vitals::Status::read(&inventory)?);
        self.inventory = Some(inventory);
        self.position = Some(position);
        self.appearance = Some(appearance);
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
                tracing::debug!(returning = self.returning, "client completed loading");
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

/// Returns the spawn position and save for editor `body` using server-owned `content`.
///
/// # Errors
///
/// Rejects malformed requests, unavailable regions and invalid definitions.
fn create(body: &[u8], content: &Content) -> Result<([f32; 3], Vec<u8>), SessionError> {
    use std::hash::{BuildHasher, RandomState};
    let request = CreatePlayer::decode(body).map_err(|error| {
        tracing::debug!(%error,"invalid character submission");
        SessionError::Unexpected
    })?;
    let random = RandomState::new().hash_one(request.region);
    let choice = usize::try_from(random % 65536).map_err(|_| SessionError::Limit)?;
    let position = world::spawn(&content.spawns, request.region, request.profession, choice)
        .ok_or(SessionError::Unexpected)?;
    if !content.editor.allows(request.profession, &request.traits) {
        tracing::debug!("invalid starting profession or trait selection");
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
    Ok((position, bytes))
}

#[cfg(test)]
#[path = "../../tests/unit/udp/join.rs"]
mod tests;
