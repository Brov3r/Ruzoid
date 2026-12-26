//! Passenger entry, placement, seat changes and exit in Build 42.23.0.
//!
//! The caller verifies the exact vehicle model, installed seats, proximity
//! and passenger ownership. Parsing a seat never transfers vehicle control.
//!
//! # Examples
//!
//! ```
//! use protocol::{connected::OnlineId, vehicles::seats::{Action, Change, Inside, Seat}};
//! let entry = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/seat-enter.bin"));
//! let change = Change::decode(entry)?;
//! assert_eq!(change.action, Action::Enter { to: Seat(2) });
//! let update = change.encode(OnlineId(4))?;
//! assert_eq!(Change::decode_update(&update)?, (change, OnlineId(4)));
//! let placed = Inside::decode(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/seat-inside.bin")))?;
//! assert_eq!(placed.vehicle, change.vehicle);
//! assert_eq!(placed.seat, Seat(2));
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::{
    connected::OnlineId,
    create::Reader,
    login::{Error, take},
    objects::VehicleId,
};

/// A zero-based model passenger index. See the [module example](crate::vehicles::seats).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Seat(
    /// Index in 0 through 5 for this catalog, with zero for the driver.
    pub u8,
);

/// Applies the largest passenger count in the Build 42.23.0 vehicle catalog.
impl Seat {
    /// Reads a signed wire index from `r`.
    ///
    /// # Errors
    ///
    /// Rejects missing or out-of-range indices.
    fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Self(u8::try_from(r.int()?).map_err(|_| Error::Index)?).checked()
    }

    /// Returns this seat if a catalog model can contain it.
    ///
    /// # Errors
    ///
    /// Rejects an index above five, even when constructed by a caller.
    fn checked(self) -> Result<Self, Error> {
        (self.0 < 6).then_some(self).ok_or(Error::Index)
    }
}

/// Validates `id` against the vehicle lookup table shared by both directions.
///
/// # Errors
///
/// Rejects negative identifiers and the excluded upper bound 32,767.
fn vehicle(id: VehicleId) -> Result<VehicleId, Error> {
    (0..i16::MAX)
        .contains(&id.0)
        .then_some(id)
        .ok_or(Error::Index)
}

/// A passenger change described by an 81, 82 or 83 envelope. See [Change].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    /// Enter the vehicle at the requested seat.
    Enter {
        /// Destination in the vehicle script.
        to: Seat,
    },
    /// Leave the currently occupied seat.
    Exit {
        /// Seat occupied immediately before leaving.
        from: Seat,
    },
    /// Move to a different seat in the same vehicle.
    Switch {
        /// Seat occupied before the move.
        from: Seat,
        /// Requested destination.
        to: Seat,
    },
}

/// A player-independent change for one vehicle. See the [module example](crate::vehicles::seats).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Change {
    /// World-local vehicle identifier.
    pub vehicle: VehicleId,
    /// Requested or confirmed transition.
    pub action: Action,
}

/// Keeps the client slot separate from the server-assigned online identity.
impl Change {
    /// Reads one complete primary-slot client `body`. See the [module example](crate::vehicles::seats).
    ///
    /// # Errors
    ///
    /// Rejects other slots, invalid vehicles, unsupported transitions and bad framing.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let (change, slot) = Self::read(body)?;
        (slot == 0).then_some(change).ok_or(Error::Index)
    }

    /// Returns the change and passenger online ID from a server `body`.
    ///
    /// See the [module example](crate::vehicles::seats).
    ///
    /// # Errors
    ///
    /// Rejects invalid online IDs, vehicles, transitions and malformed envelopes.
    pub fn decode_update(body: &[u8]) -> Result<(Self, OnlineId), Error> {
        let (change, id) = Self::read(body)?;
        (0..1024)
            .contains(&id)
            .then_some((change, OnlineId(id)))
            .ok_or(Error::Index)
    }

    /// Reads a change and the raw direction-dependent player field in `body`.
    ///
    /// # Errors
    ///
    /// Rejects unknown messages, invalid vehicle or seat references, identical
    /// switch endpoints, truncation and trailing bytes.
    fn read(body: &[u8]) -> Result<(Self, i16), Error> {
        let [0x86, 0, id @ 81..=83, fields @ ..] = body else {
            return Err(Error::Message);
        };
        let mut r = Reader(fields);
        let vehicle = vehicle(VehicleId(i16::from_be_bytes(take(&mut r.0)?)))?;
        let actor = i16::from_be_bytes(take(&mut r.0)?);
        let first = Seat::read(&mut r)?;
        let action = match id {
            81 => Action::Enter { to: first },
            82 => Action::Exit { from: first },
            _ => {
                let to = Seat::read(&mut r)?;
                if first == to {
                    return Err(Error::Field);
                }
                Action::Switch { from: first, to }
            }
        };
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok((Self { vehicle, action }, actor))
    }

    /// Builds a server update using the assigned online ID of `player`.
    ///
    /// The caller supplies the authorized transition and the resolved
    /// passenger. See the [module example](crate::vehicles::seats).
    ///
    /// # Errors
    ///
    /// Rejects invalid identifiers, invalid seats or a switch to the same seat.
    pub fn encode(self, player: OnlineId) -> Result<Vec<u8>, Error> {
        let vehicle = vehicle(self.vehicle)?;
        if !(0..1024).contains(&player.0) {
            return Err(Error::Index);
        }
        let (id, first, second) = match self.action {
            Action::Enter { to } => (81, to.checked()?, None),
            Action::Exit { from } => (82, from.checked()?, None),
            Action::Switch { from, to } if from != to => (83, from.checked()?, Some(to.checked()?)),
            Action::Switch { .. } => return Err(Error::Field),
        };
        let mut out = Vec::with_capacity(if second.is_some() { 15 } else { 11 });
        out.extend([0x86, 0, id]);
        out.extend(vehicle.0.to_be_bytes());
        out.extend(player.0.to_be_bytes());
        out.extend(i32::from(first.0).to_be_bytes());
        if let Some(to) = second {
            out.extend(i32::from(to.0).to_be_bytes());
        }
        Ok(out)
    }
}

/// A client ID 78 placement at the named `inside` offset. See [Inside::decode].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Inside {
    /// World-local vehicle identifier.
    pub vehicle: VehicleId,
    /// Existing seat whose owner must match the sender.
    pub seat: Seat,
}

/// Reads the captured position without accepting arbitrary script keys.
impl Inside {
    /// Reads a complete client `body` for the seated passenger.
    ///
    /// This packet carries no player identity. See the [module example](crate::vehicles::seats).
    ///
    /// # Errors
    ///
    /// Rejects other position names, bad identifiers and invalid framing.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let [0x86, 0, 78, fields @ ..] = body else {
            return Err(Error::Message);
        };
        let mut r = Reader(fields);
        let vehicle = vehicle(VehicleId(i16::from_be_bytes(take(&mut r.0)?)))?;
        let seat = Seat::read(&mut r)?;
        if r.text()? != "inside" {
            return Err(Error::Field);
        }
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(Self { vehicle, seat })
    }
}
