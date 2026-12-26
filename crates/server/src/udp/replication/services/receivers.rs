//! Saved calibrations and reliable readings for running world radios.

use super::*;
use anyhow::{Context, ensure};
use rusqlite::Connection;
use world::radio::Battery;

/// Local admission bound leaving capacity for other initial snapshots.
const LIMIT: usize = 4;

/// A world-owned radio at an immutable square address.
struct Device {
    /// Tile coordinates and floor in world units.
    position: [i32; 3],
    /// Verified object list index within this square.
    index: i32,
    /// Current charge reconstructed from the active world clock.
    battery: Battery,
}

/// Running stationary devices for one reset, installed before admission.
#[derive(Default)]
pub(in crate::udp) struct Receivers {
    /// Bounded devices in deterministic location order.
    entries: Vec<Device>,
}

/// Restores the trusted world layout without taking device information from peers.
impl Receivers {
    /// Loads the active `reset` from `db` and reconstructs battery levels at `elapsed`.
    ///
    /// An empty table is a world without registered stationary battery radios.
    ///
    /// # Errors
    ///
    /// Rejects SQL failures, future calibrations, excessive rows and invalid device data.
    pub(in crate::udp) fn load(
        db: &Connection,
        reset: i32,
        elapsed: Duration,
    ) -> anyhow::Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS world_radios(
            reset_id INTEGER NOT NULL,
            x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
            y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
            z INTEGER NOT NULL CHECK(z BETWEEN -32 AND 31),
            object_index INTEGER NOT NULL CHECK(object_index BETWEEN 0 AND 32767),
            installed_ms INTEGER NOT NULL CHECK(installed_ms>=0),
            initial_charge REAL NOT NULL CHECK(initial_charge>0 AND initial_charge<=1),
            minute_drain REAL NOT NULL CHECK(minute_drain BETWEEN 0.0001 AND 1),
            PRIMARY KEY(reset_id,x,y,z,object_index)
        ) STRICT;",
        )?;
        let mut query = db.prepare(
            "SELECT x,y,z,object_index,installed_ms,initial_charge,minute_drain
            FROM world_radios WHERE reset_id=?1 ORDER BY x,y,z,object_index LIMIT ?2",
        )?;
        let mut rows = query.query(rusqlite::params![reset, i64::try_from(LIMIT + 1)?])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            ensure!(
                entries.len() < LIMIT,
                "too many stationary battery radios in reset {reset}"
            );
            let position = [row.get(0)?, row.get(1)?, row.get(2)?];
            let index = i32::from(row.get::<_, i16>(3)?);
            let installed = Duration::from_millis(u64::try_from(row.get::<_, i64>(4)?)?);
            ensure!(
                installed <= elapsed,
                "future radio calibration at {position:?} index {index}"
            );
            let mut battery = Battery::new(row.get(5)?, row.get(6)?, installed)
                .with_context(|| format!("invalid radio battery at {position:?} index {index}"))?;
            social::power(position, index, battery.charge())
                .context("invalid stationary radio address")?;
            battery.advance(elapsed);
            entries.push(Device {
                position,
                index,
                battery,
            });
        }
        Ok(Self { entries })
    }
}

/// Encodes a coherent pair before starting delivery to any receiver.
impl Device {
    /// Returns charge and an optional switch for admission (`initial`) or exhaustion.
    ///
    /// # Errors
    ///
    /// Rejects an invalid address or a nonfinite or out-of-range reading.
    fn report(&self, initial: bool) -> Result<(Body, Option<Body>), Error> {
        let charge = self.battery.charge();
        let reading = social::power(self.position, self.index, charge)?.into();
        let switch = (initial || charge == 0.0)
            .then(|| social::radio_switch(self.position, self.index, charge > 0.0))
            .transpose()?
            .map(Body::from);
        Ok((reading, switch))
    }

    /// Sends one shared reading to `players`, with the switch when `initial` or exhausted.
    fn publish<'a>(&self, players: impl Iterator<Item = &'a Presence>, initial: bool) {
        let (reading, switch) = match self.report(initial) {
            Ok(pair) => pair,
            Err(error) => {
                tracing::error!(?error, position=?self.position, index=self.index, "invalid stationary radio state");
                return;
            }
        };
        for player in players {
            player.mailbox.send(reading.clone(), Mode::Reliable, None);
            if let Some(state) = &switch {
                player.mailbox.send(state.clone(), Mode::Reliable, None);
            }
        }
    }
}

/// Schedules observations independently of radio requests and weather bulletins.
impl Hub {
    /// Sends the latest switch and power readings to the entering `session` only.
    pub(in crate::udp) fn initial_radios(&self, session: SessionId) {
        if let Some(actor) = self.members.get(&session) {
            for device in &self.radios.entries {
                device.publish(std::iter::once(actor), true);
            }
        }
    }

    /// Advances the loaded devices to the tick's current active world time.
    pub(in crate::udp) fn advance_radios(&mut self) {
        for device in &mut self.radios.entries {
            if device.battery.advance(self.elapsed) && !self.members.is_empty() {
                device.publish(self.members.values(), false);
            }
        }
    }
}
