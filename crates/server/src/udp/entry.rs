//! Authenticated world admission between LoginQueueDone and the local player's ACK.

use super::{
    auth::{Gate, Work},
    game::{Game, Membership},
};
use crate::{accounts::PlayerId, bootstrap::Content};
use chrono::{Datelike, Days, NaiveDate};
use net::{Mode, ReceiptId, Session, SessionError};
use protocol::{
    climate::Snapshot,
    connect::{self, Incoming},
    connected::{ConnectedPlayer, GameTime, OnlineId},
    movement,
    raknet::Channel,
    welcome,
    world::Slot,
};
use std::{net::Ipv4Addr, time::Duration};
use tokio::sync::mpsc;
use world::simulation::{Player, SessionId};

/// Unique local receipt for the primary ConnectedPlayer, distinct from a login denial.
const CONNECTED: ReceiptId = ReceiptId(1);

/// Trusted values borrowed from the session and startup state for one polling pass.
pub(super) struct Context<'a> {
    /// Network endpoint of the game loop.
    pub(super) game: &'a Game,
    /// Admission worker used to reserve storage before sending the reply.
    pub(super) gate: &'a Gate,
    /// Shared startup metadata for the active world.
    pub(super) content: &'a Content,
    /// Account established by the login worker.
    pub(super) player: PlayerId,
    /// Process-local identity protecting reconnects against stale events.
    pub(super) session: SessionId,
    /// Connection slot reserved during admission.
    pub(super) slot: Slot,
    /// Account spelling checked by the worker.
    pub(super) username: &'a str,
    /// Address seen by the socket, never taken from player input.
    pub(super) ip: Ipv4Addr,
}

/// One guaranteed database queue position until the client confirms delivery.
pub(super) struct Visit {
    /// Capacity returned automatically if the client drops before its ACK.
    capacity: mpsc::OwnedPermit<Work>,
    /// Account that was admitted by the simulation.
    player: PlayerId,
    /// Observed remote address for this admission.
    ip: Ipv4Addr,
}

/// Session-bound progression from loading into the simulation.
#[derive(Default)]
pub(super) enum Entry {
    /// Waiting for one primary PlayerConnect.
    #[default]
    Ready,
    /// The world has yet to confirm membership.
    Joining(
        /// Reclaims the pending or admitted character on disconnect.
        Membership,
    ),
    /// ConnectedPlayer has been enqueued for reliable delivery.
    InWorld {
        /// Keeps the character in the world until this session ends.
        membership: Membership,
        /// Taken exactly once on positive delivery acknowledgment.
        visit: Option<Visit>,
    },
}

/// World entry and confirmed delivery for a single primary character.
impl Entry {
    /// Returns a release signal for a departing player, or `None` before admission.
    pub(super) fn finish(&mut self) -> Option<tokio::sync::oneshot::Receiver<()>> {
        match self {
            Self::Ready => None,
            Self::Joining(member)
            | Self::InWorld {
                membership: member, ..
            } => Some(member.finish()),
        }
    }

    /// Retains a validated movement `body` only after local player delivery.
    ///
    /// Unsupported animation, prediction or vehicle variants have no authority
    /// over positions. Discarding a bad report keeps the last accepted tile.
    pub(super) fn movement(&mut self, body: &[u8]) {
        if let Self::InWorld {
            membership,
            visit: None,
        } = self
        {
            let report = if body.starts_with(&[0x86, 0, 14]) {
                movement::Motion::decode_unreliable(body)
            } else {
                movement::Motion::decode(body)
            };
            match report {
                Ok(update) => membership.animate(update),
                Err(error) => tracing::trace!(%error, length=body.len(), "discarded player update"),
            }
        }
    }

    /// Returns whether `body` has a handler after load completion.
    ///
    /// Unimplemented gameplay messages are logged only at trace level.
    /// They cannot mutate state and never enter the per-player queue.
    ///
    /// # Errors
    ///
    /// Rejects invalid envelopes, repeated login or stale loading transitions.
    pub(super) fn handles(&self, body: &[u8]) -> Result<bool, SessionError> {
        match body {
            [0x86, 0, 1..=5, ..] => Err(SessionError::Unexpected),
            [0x86, 0, 6 | 41 | 100 | 194 | 209 | 210, ..] => Ok(true),
            [0x86, _, _, ..] => Ok(false),
            _ => Err(SessionError::Unexpected),
        }
    }

    /// Handles one client `body` for the authenticated `context` at saved `position`.
    ///
    /// Replies from `session` are appended to `out`. Client skill and radio
    /// reports do not replace the server-owned character.
    ///
    /// # Errors
    ///
    /// Rejects malformed or repeated admissions and unavailable delivery capacity.
    pub(super) fn receive(
        &mut self,
        body: &[u8],
        context: &Context<'_>,
        position: [f32; 3],
        session: &mut Session,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<(), SessionError> {
        let now = context.game.nanos();
        match Incoming::decode_at(body, now).map_err(|error| {
            tracing::debug!(?error, length = body.len(), "invalid world entry message");
            SessionError::Unexpected
        })? {
            Incoming::TimeSync { client_time } => {
                let reply = connect::time_sync_reply(client_time, now);
                out.extend(session.send(&reply, None)?);
            }
            Incoming::SyncPerks { .. } | Incoming::SyncEquippedRadioFreq { .. } => {}
            Incoming::PlayerConnect(request) => {
                if !matches!(self, Self::Ready) {
                    return Err(SessionError::Unexpected);
                }
                let player = Player {
                    session: context.session,
                    position,
                    width: request.width,
                };
                *self = Self::Joining(context.game.enter(context.player, player)?);
                tracing::debug!(width = request.width, "submitted player to world");
            }
        }
        Ok(())
    }

    /// Emits initial chat, player and climate records once the game loop accepts `context`.
    ///
    /// Uses the authoritative `position` and saved survival `hours` for entry.
    /// Once published, the simulation owns the clock. Append datagrams from `session`
    /// to `out`. Channel membership precedes the welcome message.
    /// No response is produced during pending ticks.
    ///
    /// # Errors
    ///
    /// Fails closed on rejected membership, invalid world data or exhausted
    /// database or transport capacity. The caller drops the whole batch on error.
    pub(super) fn poll(
        &mut self,
        context: &Context<'_>,
        position: [f32; 3],
        hours: Option<f64>,
        session: &mut Session,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<(), SessionError> {
        if let Self::InWorld { membership, .. } = self {
            return membership.submit(context.game);
        }
        if session.pending_count() >= 20 {
            return Ok(());
        }
        let Self::Joining(membership) = self else {
            return Ok(());
        };
        let Some(elapsed) = membership.poll()? else {
            return Ok(());
        };
        let online_id = OnlineId(i16::from(context.slot.0) * 4);
        let time = clock(
            elapsed,
            context.content.frequency,
            context.content.last_wipe,
        )?;
        let sky = climate(&time, context.content.reset_id);
        let weather = entry_weather(elapsed, &time, &sky)?;
        let lighting = sky.encode().map_err(|_| SessionError::Mismatch)?;
        let response = ConnectedPlayer {
            online_id,
            // Reserve negative session-local IDs below -1, outside the
            // nonnegative range assigned to inventory items at creation.
            bare_hands: super::replication::bare_hands(online_id),
            position,
            username: context.username,
            time,
            hours_survived: hours.ok_or(SessionError::Mismatch)?,
        }
        .encode_with_safety(protocol::connected::Safety {
            enabled: membership.safety_enabled,
            ..Default::default()
        })
        .map_err(|_| SessionError::Mismatch)?;
        let visit = Visit {
            capacity: context.gate.reserve_visit()?,
            player: context.player,
            ip: context.ip,
        };
        // The client may display its MOTD inside the ConnectedPlayer handler.
        use protocol::social::{self, ChatId, Kind};
        let [tabs, server, active, ready] = welcome::messages();
        out.extend(session.send(&tabs, Some(Channel(0)))?);
        for (id, kind) in [
            (2, Kind::Shout),
            (1, Kind::Say),
            (3, Kind::Radio),
            (0, Kind::General),
        ] {
            let message =
                social::join(ChatId(id), kind, None).map_err(|_| SessionError::Mismatch)?;
            out.extend(session.send(&message, Some(Channel(0)))?);
            out.extend(session.send(&active, Some(Channel(0)))?);
        }
        for message in [server, active, ready] {
            out.extend(session.send(&message, Some(Channel(0)))?);
        }
        out.extend(session.send(&weather, None)?);
        out.extend(session.send_with(&response, Mode::Ordered(Channel(0)), Some(CONNECTED))?);
        let role = protocol::services::user_role(online_id).map_err(|_| SessionError::Mismatch)?;
        out.extend(session.send(&role, Some(Channel(0)))?);
        // The client takes its ambient light from the separate reliable climate record.
        out.extend(session.send(&lighting, None)?);
        out.extend(session.send(&protocol::environment::SyncPuddles.encode(), None)?);
        let Self::Joining(membership) = std::mem::take(self) else {
            return Err(SessionError::Unexpected);
        };
        *self = Self::InWorld {
            membership,
            visit: Some(visit),
        };
        Ok(())
    }

    /// Submits one visit when `session` acknowledges the complete player reply.
    ///
    /// Returns true only on the first successful acknowledgment for this entry.
    ///
    /// # Errors
    ///
    /// A failed delivery ends the session without writing a visit.
    pub(super) fn confirm(&mut self, session: &mut Session) -> Result<bool, SessionError> {
        let Self::InWorld {
            visit: pending @ Some(_),
            ..
        } = self
        else {
            return Ok(false);
        };
        for receipt in session.take_receipts() {
            if receipt.id == CONNECTED {
                if !receipt.delivered {
                    return Err(SessionError::Timeout);
                }
                if let Some(Visit {
                    capacity,
                    player,
                    ip,
                }) = pending.take()
                {
                    capacity.send(Work::Visit { player, ip });
                    return Ok(true);
                }
                break;
            }
        }
        Ok(false)
    }
}

/// Builds the entry weather for `elapsed` real time, local `time` and dry `sky`.
///
/// The world begins at 09:00. The same sixteen-fold clock drives every
/// ten-minute tick and each local midnight, including after a restart.
///
/// # Errors
///
/// Rejects a counter outside the signed wire range or an invalid climate field.
fn entry_weather(
    elapsed: Duration,
    time: &GameTime,
    sky: &Snapshot,
) -> Result<Vec<u8>, SessionError> {
    use protocol::reference::{
        self, Direction,
        Value::{Bool, F32, I32, U8, Utf},
    };
    let periods = elapsed.as_millis() * 16 / 600_000;
    let counter = |n| i32::try_from(n).map(I32).map_err(|_| SessionError::Limit);
    let minimum = 57.0 - 24.0 * sky.fog_intensity;
    let maximum = minimum + 12.0 + 21.0 * sky.daylight_strength * (1.0 - sky.fog_intensity);
    reference::encode(
        188,
        Direction::Server,
        &[
            U8(12),
            U8(3),
            Bool(false),
            F32(0.),
            F32(0.24),
            F32(1.),
            F32(minimum),
            F32(maximum),
            Utf("sunny"),
            counter(periods / 288)?,
            counter(periods % 288)?,
            counter((periods + 54) / 144)?,
            U8(0),
            U8(0),
            F32(time.hour),
        ],
    )
    .map_err(|_| SessionError::Mismatch)
}

/// Samples the dry weather in world `reset` at validated local `time`.
///
/// Calendar keys remain stable across shutdown and are independent of join order.
pub(super) fn climate(time: &GameTime, reset: i32) -> Snapshot {
    let mut sky = initial_climate(time.hour);
    let date = time
        .year
        .wrapping_mul(372)
        .wrapping_add(time.month * 31 + time.day);
    let mut seed = reset.cast_unsigned() ^ date.cast_unsigned().wrapping_mul(0x9E37_79B9);
    let mut sample = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f32::from(seed.to_be_bytes()[0]) / 255.0
    };
    let cover = sample();
    let breeze = sample();
    let moisture = sample();
    let angle = sample() * 2.0 - 1.0;
    let afternoon = (time.hour * std::f32::consts::PI / 24.0).sin().powi(2);
    let fog = ((moisture - 0.7) * 2.0).max(0.0);
    let morning = (1.0 - (time.hour - 6.0).abs() / 3.0).max(0.0);
    sky.day_do_fog = fog > 0.0;
    sky.day_fog_strength = fog;
    sky.fog_intensity = fog * morning;
    sky.wind_intensity = 0.1 + breeze * afternoon * 0.55;
    sky.wind_power = sky.wind_intensity;
    sky.wind_angle_intensity = angle * afternoon;
    sky.humidity = 0.45 + moisture * 0.45 * (1.0 - afternoon);
    sky.cloud_intensity = 0.1 + cover * afternoon * 0.65;
    sky.temperature += afternoon * (3.0 * breeze - 4.0 * cover);
    sky.view_distance *= 1.0 - 0.55 * sky.fog_intensity;
    sky
}

/// Builds the clear-weather entry snapshot at fractional local `hour` in `0..24`.
///
/// Ruzoid uses separate summer twilight and daylight curves. Night ends
/// before daylight peaks, as in both 09:00 samples. A late arrival uses the
/// same active world clock as the local player reply. The two RGBA groups
/// describe indoor and outdoor light respectively.
pub(super) fn initial_climate(hour: f32) -> Snapshot {
    let distance = (hour - 13.0).abs();
    let daylight = ((8.0 - distance) / 4.7).clamp(0.0, 1.0);
    let night = ((distance - 6.0) / 2.0).clamp(0.0, 1.0);
    let wind = 0.1;
    Snapshot {
        desaturation: 0.04 + night * 0.24,
        global_light_intensity: 0.4,
        night_strength: night,
        precipitation_intensity: 0.0,
        temperature: 15.0 + daylight * 7.0,
        fog_intensity: 0.0,
        wind_intensity: wind,
        wind_angle_intensity: 0.0,
        cloud_intensity: 0.1,
        ambient: 0.12 + daylight * 0.88,
        view_distance: 30.0 + 60.0 * daylight,
        daylight_strength: daylight,
        humidity: 0.45,
        global_light: [
            0.05 + 0.17 * daylight,
            0.08 + 0.16 * daylight,
            0.16 + 0.1 * daylight,
            0.35,
            0.08 + 0.58 * daylight,
            0.12 + 0.56 * daylight,
            0.2 + 0.5 * daylight,
            0.7,
        ],
        fog_color: [0.85, 0.9, 1.0, 1.0, 0.85, 0.9, 1.0, 1.0],
        air_mass: 0.0,
        air_mass_daily: 0.0,
        air_mass_temperature: 0.0,
        wind_power: wind,
        day_do_fog: false,
        day_fog_strength: 0.0,
    }
}

/// Builds the entry clock from active real `elapsed` time, the world's emergency
/// `frequency` in kHz and `last_wipe` in Unix seconds.
///
/// The current sandbox starts at 09:00 on July 9, 1993. DayLength 4 gives
/// 90 real minutes per game day, or sixteen game seconds per real second.
///
/// # Errors
///
/// Rejects a date or duration outside the representable game calendar.
pub(super) fn clock(
    elapsed: Duration,
    frequency: u32,
    last_wipe: u32,
) -> Result<GameTime, SessionError> {
    let seconds =
        u64::try_from(elapsed.as_millis() * 16 / 1000).map_err(|_| SessionError::Limit)?;
    let since_midnight = seconds.checked_add(9 * 3600).ok_or(SessionError::Limit)?;
    let date = NaiveDate::from_ymd_opt(1993, 7, 9)
        .and_then(|start| start.checked_add_days(Days::new(since_midnight / 86400)))
        .ok_or(SessionError::Limit)?;
    let hours = u16::try_from(since_midnight / 3600 % 24).map_err(|_| SessionError::Limit)?;
    let fraction = u16::try_from(since_midnight % 3600).map_err(|_| SessionError::Limit)?;
    let hour = f32::from(hours) + f32::from(fraction) / 3600.0;
    Ok(GameTime {
        nights_survived: i32::try_from(since_midnight.saturating_sub(7 * 3600) / 86400)
            .map_err(|_| SessionError::Limit)?,
        previous_hour: hour,
        hour,
        day: i32::try_from(date.day0()).map_err(|_| SessionError::Limit)?,
        month: i32::try_from(date.month0()).map_err(|_| SessionError::Limit)?,
        year: date.year(),
        frequency,
        last_wipe,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/udp/entry.rs"]
mod tests;
