//! Dynamic emergency broadcasts and the aggregate station listener flag.

use super::*;
use crate::udp::entry;

/// An hour on the sixteen-fold world clock, in elapsed real seconds.
const HOUR: u64 = 3600 / 16;

/// Station state for the single radio service in the world directory.
#[derive(Default)]
pub(in crate::udp::replication) struct Station {
    /// Positive kHz advertised at login, absent before setup.
    channel: Option<i32>,
    /// At least one affirmative radio report in the current ten-minute interval.
    listening: bool,
}

/// Checks device reports independently of transmission scheduling.
impl Station {
    /// Observes a primary device report in `body` for the current channel.
    ///
    /// # Errors
    ///
    /// Rejects malformed or unsupported messages. Other channels cannot tune the station.
    pub(super) fn report(&mut self, body: &[u8]) -> Result<(), Error> {
        let Request::Listen { channel, tv } = Request::decode(body, |_| None)? else {
            return Err(Error::Message);
        };
        if !tv && Some(channel) == self.channel {
            self.listening = true;
        }
        Ok(())
    }
}

/// Generates independent bulletins from the same world data as climate sync.
impl Hub {
    /// Installs the world's radio `frequency` in kHz.
    ///
    /// # Errors
    ///
    /// Rejects a zero or unrepresentable signed channel.
    pub(in crate::udp) fn set_station(&mut self, frequency: u32) -> Result<(), Error> {
        let channel = i32::try_from(frequency).map_err(|_| Error::Field)?;
        if channel <= 0 {
            return Err(Error::Field);
        }
        self.station = Station {
            channel: Some(channel),
            listening: false,
        };
        Ok(())
    }

    /// Advances one climate boundary from `previous` to `elapsed` for world `reset`.
    ///
    /// The channel receives one new report on an hour crossing. An inactive world
    /// produces no work and a slow tick never replays obsolete forecasts.
    pub(in crate::udp) fn weather_radio(
        &mut self,
        previous: Duration,
        elapsed: Duration,
        reset: i32,
    ) {
        let listening = std::mem::take(&mut self.station.listening);
        let Some(channel) = self.station.channel else {
            return;
        };
        if self.members.is_empty() || elapsed.as_secs() / HOUR <= previous.as_secs() / HOUR {
            return;
        }
        let Ok(time) = entry::clock(elapsed, 0, 0) else {
            tracing::error!("weather bulletin outside supported calendar");
            return;
        };
        let sky = entry::climate(&time, reset);
        let text = format!(
            "Local weather at {:02.0}h. Temperature {:.1} C. Relative humidity {:.0}%.",
            time.hour.floor(),
            sky.temperature,
            sky.humidity * 100.0
        );
        let wave = social::Wave {
            source: [0, 0],
            channel,
            text: &text,
            codes: "",
            color: [1.; 3],
            strength: -1,
            tv: false,
        };
        match wave.encode() {
            Ok(body) => {
                tracing::trace!(channel, listening, "publishing hourly radio weather");
                self.broadcast_world(body.into());
            }
            Err(error) => tracing::error!(%error,channel,"could not encode radio weather"),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/udp/replication/services/broadcast.rs"]
mod tests;
