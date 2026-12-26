//! Server ID 70 updates for a published four-seat CarNormal.
//!
//! The caller owns part availability, seat occupancy and control transfers.
//! These fields project current state without changing the vehicle.
//!
//! # Examples
//!
//! ```
//! use protocol::{connected::OnlineId, objects::VehicleId, vehicles::{
//!     seats::Seat, updates::{Authority, Door, Update},
//! }};
//! let driver = OnlineId(4);
//! let mut change = Update::new(VehicleId(217), [10_605.87, 10_409.5, 0.33306]);
//! change.passengers = Some([Some(driver), None, None, None]);
//! change.door = Some(Door { seat: Seat(0), open: true });
//! let body = change.encode()?;
//! assert_eq!(&body, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/door-driver.bin")));
//! change.authority = Some(Authority::Driver(driver));
//! assert_eq!(change.encode()?.len(), 46);
//! let panels = Update::new(change.vehicle, change.position);
//! let hood = panels.encode_panel(protocol::vehicles::doors::Panel::Hood, true)?;
//! assert_eq!(hood.len(), 32);
//! let locked = panels.encode_trunk_lock(true)?;
//! assert_eq!(locked.len(), 32);
//! let stoplights = panels.encode_stoplights(true)?;
//! assert_eq!(stoplights.len(), 29);
//! assert_eq!(panels.encode_lights(true, false)?.len(), 29);
//! assert_eq!(panels.encode_lights_with_power(true, false, false)?.len(), 29);
//! assert_eq!(panels.encode_horn(true)?.len(), 25);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use super::{
    doors::Panel,
    heater::{Heater, TABLE_BYTES},
    seats::Seat,
};
use crate::{connected::OnlineId, login::Error, objects::VehicleId};

/// Vehicle simulation ownership for an [update](Update).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Authority {
    /// Return control to the server and clear the player ID.
    Server,
    /// Assign control to the driver, interpreted as remote by other clients.
    Driver(
        /// Online ID of the occupant of seat zero.
        OnlineId,
    ),
}

/// State of an installed, unlocked door with an intact lock. See [Update].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Door {
    /// Adjacent seat in front-left, front-right, rear-left, rear-right order.
    pub seat: Seat,
    /// Whether the door is currently open.
    pub open: bool,
}

/// Observed engine states for an [engine update](Engine).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EngineState {
    /// Engine at rest.
    Idle,
    /// Starter operating.
    Starting,
    /// Successful ignition before entering the running state.
    StartingSuccess,
    /// Engine running.
    Running,
    /// Shutdown with the explicit TurnedOff reason.
    TurnedOff,
}

/// Engine state and effective features of this vehicle. See [Update].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Engine {
    /// Current phase, independent of the owner and passenger list.
    pub state: EngineState,
    /// Quality in the inclusive range 0 to 100.
    pub quality: i32,
    /// Effective nonnegative loudness in game units.
    pub loudness: i32,
    /// Effective nonnegative power in game units.
    pub power: i32,
}

/// One server projection. Absent fields leave the corresponding state alone.
///
/// See the [module example](crate::vehicles::updates).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Update {
    /// Previously published vehicle table index.
    pub vehicle: VehicleId,
    /// World X and Y in tiles, followed by vertical physics position.
    pub position: [f32; 3],
    /// All four occupants in script order, with inner absence for a vacant seat.
    pub passengers: Option<[Option<OnlineId>; 4]>,
    /// Control transfer, including an explicit release to the server.
    pub authority: Option<Authority>,
    /// One changed door, indexed by its adjacent seat.
    pub door: Option<Door>,
    /// An independent engine message, sent without any other changed fields.
    pub engine: Option<Engine>,
}

/// Construction and serialization of the observed update combinations.
impl Update {
    /// Starts a change for `vehicle` at `position` with no fields selected.
    ///
    /// Select at least one field before [encoding](Self::encode).
    /// See the [module example](crate::vehicles::updates).
    pub const fn new(vehicle: VehicleId, position: [f32; 3]) -> Self {
        Self {
            vehicle,
            position,
            passengers: None,
            authority: None,
            door: None,
            engine: None,
        }
    }

    /// Returns the mask and byte count excluding the final terminator.
    ///
    /// A separate `panel` selects the same door-only block as a passenger door.
    ///
    /// # Errors
    ///
    /// Rejects empty or unsupported combinations of selected blocks.
    fn layout(&self, panel: bool) -> Result<(u16, u16), Error> {
        if panel && (self.door.is_some() || self.passengers.is_some() || self.authority.is_some()) {
            return Err(Error::Message);
        }
        match (
            self.engine,
            self.door.is_some() || panel,
            self.authority.is_some(),
            self.passengers.is_some(),
        ) {
            (Some(engine), false, false, false) => {
                Ok((4, 13 + u16::from(engine.state == EngineState::TurnedOff)))
            }
            (None, true, false, false) => Ok((0x0200, 10)),
            (None, false, true, false) => Ok((0x2000, 6)),
            (None, false, false, true) => Ok((0x4000, 8)),
            (None, true, false, true) => Ok((0x4200, 18)),
            (None, false, true, true) => Ok((0x6000, 14)),
            (None, true, true, true) => Ok((0x6200, 24)),
            _ => Err(Error::Message),
        }
    }

    /// Checks the projection before allocating an output buffer.
    ///
    /// # Errors
    ///
    /// Rejects invalid IDs, coordinates, engine values or seat assignments.
    fn validate(&self) -> Result<(), Error> {
        let [x, y, height] = self.position;
        if !(0..i16::MAX).contains(&self.vehicle.0)
            || self.door.is_some_and(|door| door.seat.0 >= 4)
        {
            return Err(Error::Index);
        }
        if !(0.0..65536.0).contains(&x) || !(0.0..65536.0).contains(&y) || !height.is_finite() {
            return Err(Error::Field);
        }
        if let Some(engine) = self.engine
            && (!(0..=100).contains(&engine.quality) || engine.loudness < 0 || engine.power < 0)
        {
            return Err(Error::Field);
        }
        if let Some(Authority::Driver(id)) = self.authority
            && (!(0..1024).contains(&id.0)
                || self.passengers.is_some_and(|[first, ..]| first != Some(id)))
        {
            return Err(Error::Index);
        }
        if let Some(seats) = self.passengers {
            let mut occupied = seats.into_iter().flatten();
            while let Some(id) = occupied.next() {
                if !(0..1024).contains(&id.0) || occupied.clone().any(|other| other == id) {
                    return Err(Error::Index);
                }
            }
        }
        Ok(())
    }

    /// Returns the complete big-endian game envelope for reliable ordered delivery.
    ///
    /// A door and control change together require the complete passenger list.
    /// Engine changes travel separately. See the [module example](crate::vehicles::updates).
    ///
    /// # Errors
    ///
    /// Rejects missing or unsupported selections, invalid table indices, duplicate
    /// occupants, a driver inconsistent with the supplied seats, invalid engine
    /// features, nonfinite positions and horizontal coordinates outside `[0, 65536)`.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.encode_selected(None)
    }

    /// Encodes one installed CarNormal `panel` with its new `open` flag.
    ///
    /// Start with [Self::new] and leave the other fields unselected. See
    /// the [module example](crate::vehicles::updates). Both locks are intact
    /// and unlocked. No trunk contents or engine state accompany the change.
    ///
    /// # Errors
    ///
    /// Rejects any other selected field, invalid vehicle indices, nonfinite
    /// positions or horizontal coordinates outside `[0, 65536)`.
    pub fn encode_panel(&self, panel: Panel, open: bool) -> Result<Vec<u8>, Error> {
        self.encode_selected(Some((panel, open, false)))
    }

    /// Publishes the closed, intact trunk door with its current `locked` flag.
    ///
    /// Start with [Self::new] and no other fields selected.
    /// See the [module example](crate::vehicles::updates).
    ///
    /// # Errors
    ///
    /// Rejects any other selected field, invalid vehicle indices, nonfinite
    /// positions or horizontal coordinates outside `[0, 65536)`.
    pub fn encode_trunk_lock(&self, locked: bool) -> Result<Vec<u8>, Error> {
        self.encode_selected(Some((Panel::Trunk, false, locked)))
    }

    /// Encodes the CarNormal brake light switch `on` with headlights and four lamps off.
    ///
    /// Use a fresh [Self::new] with no other selected fields. The caller
    /// resolves the driver and vehicle for the [switch command](super::stoplights::command).
    /// See the [module example](crate::vehicles::updates).
    ///
    /// # Errors
    ///
    /// Rejects additional selections, invalid vehicle indices, nonfinite
    /// coordinates or horizontal positions outside `[0, 65536)`.
    pub fn encode_stoplights(&self, on: bool) -> Result<Vec<u8>, Error> {
        self.encode_lights(false, on)
    }

    /// Projects `headlights` and `stoplights` on an intact, powered CarNormal.
    ///
    /// All four lamps follow the headlight switch. See the
    /// [module example](crate::vehicles::updates).
    ///
    /// # Errors
    ///
    /// Rejects invalid IDs, coordinates and other selected fields.
    pub fn encode_lights(&self, headlights: bool, stoplights: bool) -> Result<Vec<u8>, Error> {
        self.encode_lights_with_power(headlights, stoplights, true)
    }

    /// Projects independent `headlights` and `stoplights` switches and four installed bulbs.
    ///
    /// Set `powered` when the battery has positive charge. An empty battery
    /// leaves both switches intact and disables the individual lamps.
    /// See the [module example](crate::vehicles::updates).
    ///
    /// # Errors
    ///
    /// Rejects invalid IDs, coordinates and other selected fields.
    pub fn encode_lights_with_power(
        &self,
        headlights: bool,
        stoplights: bool,
        powered: bool,
    ) -> Result<Vec<u8>, Error> {
        let mut body = self.signal_header(8, 7)?;
        body.extend([u8::from(headlights), u8::from(stoplights), 4]);
        body.extend([u8::from(headlights && powered); 4]);
        body.push(255);
        Ok(body)
    }

    /// Encodes the CarNormal horn switch `on` without alarms or lightbar modes.
    ///
    /// Use a fresh [Self::new] with no other selected fields. See the
    /// [module example](crate::vehicles::updates).
    ///
    /// # Errors
    ///
    /// Rejects invalid IDs, coordinates and other selected fields.
    pub fn encode_horn(&self, on: bool) -> Result<Vec<u8>, Error> {
        let mut body = self.signal_header(1024, 3)?;
        body.extend([if on { 4 } else { 0 }, 0, 0, 255]);
        Ok(body)
    }

    /// Publishes `heater` as part 12 of an existing CarNormal.
    ///
    /// Use a fresh [Self::new] with no additional selections. The server
    /// owns engine and seat checks. See the [heater example](super::heater).
    ///
    /// # Errors
    ///
    /// Rejects invalid IDs, coordinates, dial positions and other selections.
    pub fn encode_heater(&self, heater: Heater) -> Result<Vec<u8>, Error> {
        let part_bytes = 3 + TABLE_BYTES;
        let mut body = self.signal_header(16, 4 + part_bytes)?;
        body.push(1);
        body.extend(part_bytes.to_be_bytes());
        body.push(12);
        body.extend(TABLE_BYTES.to_be_bytes());
        heater.write(&mut body)?;
        body.extend([255, 255]);
        Ok(body)
    }

    /// Begins a single control field with a known `mask` and `size`.
    ///
    /// # Errors
    ///
    /// Rejects an existing selection, invalid identity or invalid coordinates.
    fn signal_header(&self, mask: u16, size: u16) -> Result<Vec<u8>, Error> {
        if self.engine.is_some()
            || self.door.is_some()
            || self.authority.is_some()
            || self.passengers.is_some()
        {
            return Err(Error::Message);
        }
        self.header(mask, size)
    }

    /// Begins the envelope for a checked `mask` with `size` bytes before the terminator.
    ///
    /// # Errors
    ///
    /// Rejects invalid identities, positions, seats or engine parameters.
    fn header(&self, mask: u16, size: u16) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let mut body = Vec::with_capacity(22 + usize::from(size));
        body.extend([0x86, 0, 70]);
        body.extend(self.vehicle.0.to_be_bytes());
        for coordinate in self.position {
            body.extend(coordinate.to_be_bytes());
        }
        body.extend(mask.to_be_bytes());
        body.extend(size.to_be_bytes());
        Ok(body)
    }

    /// Serializes the checked fields or an independent `panel` with open and lock flags.
    ///
    /// # Errors
    ///
    /// Rejects invalid state and unsupported field combinations before writing.
    fn encode_selected(&self, panel: Option<(Panel, bool, bool)>) -> Result<Vec<u8>, Error> {
        let (mask, size) = self.layout(panel.is_some())?;
        let mut body = self.header(mask, size)?;
        if let Some(engine) = self.engine {
            body.push(match engine.state {
                EngineState::Idle => 0,
                EngineState::Starting => 1,
                EngineState::StartingSuccess => 3,
                EngineState::Running => 5,
                EngineState::TurnedOff => 7,
            });
            for value in [engine.quality, engine.loudness, engine.power] {
                body.extend(value.to_be_bytes());
            }
            if engine.state == EngineState::TurnedOff {
                body.push(6);
            }
        }
        let door = match panel {
            Some((Panel::Hood, open, locked)) => Some((11, open, locked)),
            Some((Panel::Trunk, open, locked)) => Some((0, open, locked)),
            // CarNormal's four passenger door parts follow seat order in the full save.
            None => self.door.map(|door| (19 + door.seat.0, door.open, false)),
        };
        if let Some((part, open, locked)) = door {
            body.extend([
                1,
                0,
                6,
                part,
                0,
                3,
                u8::from(open),
                u8::from(locked),
                0,
                255,
            ]);
        }
        if let Some(authority) = self.authority {
            let (mode, player) = match authority {
                Authority::Server => (0_i32, -1),
                Authority::Driver(id) => (3, id.0),
            };
            body.extend(mode.to_be_bytes());
            body.extend(player.to_be_bytes());
        }
        if let Some(seats) = self.passengers {
            for occupant in seats {
                body.extend(occupant.map_or(-1, |id| id.0).to_be_bytes());
            }
        }
        body.push(255);
        Ok(body)
    }
}
