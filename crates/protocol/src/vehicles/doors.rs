//! Vehicle door requests in primary-slot timed action ID 122.
//!
//! Decoding supplies an untrusted action and part reference. It does not
//! check ownership, resolve locks, alter vehicle state or start a timer.
//!
//! # Examples
//!
//! ```
//! use protocol::{objects::VehicleId, vehicles::doors::{LeftDoor, Operation, Request}};
//! let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/door-open-rear.bin"));
//! let request = Request::decode(body)?;
//! assert_eq!(request.vehicle, VehicleId(254));
//! assert_eq!(request.operation, Operation::Open(LeftDoor::Rear));
//! let passenger = protocol::vehicles::doors::PassengerRequest::decode(body)?;
//! assert_eq!(passenger.seat, protocol::vehicles::seats::Seat(2));
//! assert!(passenger.open);
//! use protocol::vehicles::doors::{Panel, PanelRequest};
//! let hood = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/door-open-hood.bin"));
//! let request = PanelRequest::decode(hood)?;
//! assert_eq!(request.panel, Panel::Hood);
//! assert!(request.open);
//! use protocol::vehicles::doors::{LockRequest, LockTarget};
//! let lock = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/door-lock.bin"));
//! let request = LockRequest::decode(lock)?;
//! assert_eq!(request.target, LockTarget::Trunk);
//! assert!(request.locked);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use super::seats::Seat;
use crate::{
    connected::OnlineId,
    create::Reader,
    equipment::ActionId,
    login::{Error, take},
    objects::VehicleId,
};

/// A captured left-side part identified by script name. See [Operation].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LeftDoor {
    /// The part named `DoorFrontLeft`.
    Front,
    /// The part named `DoorRearLeft`.
    Rear,
}

/// A requested door operation with the corresponding part. See [Request].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    /// Attempt to unlock the part named `TrunkDoor`.
    UnlockTrunk,
    /// Open a passenger door.
    Open(
        /// Target on the left of the vehicle.
        LeftDoor,
    ),
    /// Close a passenger door.
    Close(
        /// Target on the left of the vehicle.
        LeftDoor,
    ),
}

/// A client door request from slot zero. See the [module example](crate::vehicles::doors).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    /// Nonzero reference in the player's timed action sequence.
    pub action: ActionId,
    /// Claimed online identity from the character argument.
    pub actor: OnlineId,
    /// World-local vehicle identifier from the part argument.
    pub vehicle: VehicleId,
    /// Observed action and matching target type.
    pub operation: Operation,
}

/// Checks typed request arguments without interpreting client scripts.
impl Request {
    /// Decodes a complete client `body`. See the [module example](crate::vehicles::doors).
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, references, player or vehicle IDs, nonprimary
    /// slots, unknown actions, mismatched parts, vehicle substitution, reordered
    /// keys, missing fields and trailing data.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let fields = Fields::read(body)?;
        let operation = match (fields.kind, fields.part) {
            ("ISUnlockVehicleDoor", "TrunkDoor") => Operation::UnlockTrunk,
            ("ISOpenVehicleDoor", "DoorFrontLeft") => Operation::Open(LeftDoor::Front),
            ("ISOpenVehicleDoor", "DoorRearLeft") => Operation::Open(LeftDoor::Rear),
            ("ISCloseVehicleDoor", "DoorFrontLeft") => Operation::Close(LeftDoor::Front),
            ("ISCloseVehicleDoor", "DoorRearLeft") => Operation::Close(LeftDoor::Rear),
            _ => return Err(Error::Field),
        };
        Ok(Self {
            action: fields.action,
            actor: fields.actor,
            vehicle: fields.vehicle,
            operation,
        })
    }
}

/// A CarNormal passenger door request. See the [module example](crate::vehicles::doors).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PassengerRequest {
    /// Nonzero timed action reference.
    pub action: ActionId,
    /// Claimed online identity from the character argument.
    pub actor: OnlineId,
    /// Matching vehicle identifier from both typed arguments.
    pub vehicle: VehicleId,
    /// CarNormal passenger index for the named part, from zero to three.
    pub seat: Seat,
    /// True for opening the door, false for closing it.
    pub open: bool,
}

/// Resolves installed passenger door names independently of trunk operations.
impl PassengerRequest {
    /// Reads one complete client `body`. See the [module example](crate::vehicles::doors).
    ///
    /// Callers must check the model, actor, action reference and reachability.
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, references, identities, slots, mismatched vehicle
    /// arguments, reordered keys, unsupported actions and unknown door names.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let fields = Fields::read(body)?;
        let open = fields.open()?;
        let seat = match fields.part {
            "DoorFrontLeft" => Seat(0),
            "DoorFrontRight" => Seat(1),
            "DoorRearLeft" => Seat(2),
            "DoorRearRight" => Seat(3),
            _ => return Err(Error::Field),
        };
        Ok(Self {
            action: fields.action,
            actor: fields.actor,
            vehicle: fields.vehicle,
            seat,
            open,
        })
    }
}

/// An installed CarNormal panel. See the [module example](crate::vehicles::doors).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Panel {
    /// The hood named `EngineDoor`.
    Hood,
    /// The lid named `TrunkDoor`, distinct from the inventory behind it.
    Trunk,
}

/// A primary player's panel operation. See the [module example](crate::vehicles::doors).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PanelRequest {
    /// Nonzero timed action reference.
    pub action: ActionId,
    /// Claimed online identity from the character argument.
    pub actor: OnlineId,
    /// Matching vehicle identifier from both typed arguments.
    pub vehicle: VehicleId,
    /// Requested panel, independently of any passenger seat.
    pub panel: Panel,
    /// True for opening the panel, false for closing it.
    pub open: bool,
}

/// Checks a complete panel operation with the same framing as a passenger door.
impl PanelRequest {
    /// Reads one client `body`. See the [module example](crate::vehicles::doors).
    ///
    /// The caller checks the model, actor, action sequence and reachability.
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, slots, IDs, mismatched vehicle arguments,
    /// reordered keys, other parts, unlock requests and trailing data.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let fields = Fields::read(body)?;
        let open = fields.open()?;
        let panel = match fields.part {
            "EngineDoor" => Panel::Hood,
            "TrunkDoor" => Panel::Trunk,
            _ => return Err(Error::Field),
        };
        Ok(Self {
            action: fields.action,
            actor: fields.actor,
            vehicle: fields.vehicle,
            panel,
            open,
        })
    }
}

/// A part with a captured lock request. See the [module example](crate::vehicles::doors).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LockTarget {
    /// The installed trunk lid named `TrunkDoor`.
    Trunk,
}

/// A two-argument lock operation. See the [module example](crate::vehicles::doors).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LockRequest {
    /// Nonzero reference in the player's timed action sequence.
    pub action: ActionId,
    /// Claimed online identity from the character argument.
    pub actor: OnlineId,
    /// The vehicle named by the part argument.
    pub vehicle: VehicleId,
    /// Script part to which the operation applies.
    pub target: LockTarget,
    /// True for locking, false for unlocking.
    pub locked: bool,
}

/// Parses the lock intent without granting access to the part.
impl LockRequest {
    /// Reads one complete client `body`. See the [module example](crate::vehicles::doors).
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, references, identities, slots, unexpected
    /// arguments, unsupported actions, unrecognized targets or trailing bytes.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let fields = Fields::read(body)?;
        let locked = match fields.kind {
            "ISLockVehicleDoor" => true,
            "ISUnlockVehicleDoor" => false,
            _ => return Err(Error::Field),
        };
        let target = match fields.part {
            "TrunkDoor" => LockTarget::Trunk,
            _ => return Err(Error::Field),
        };
        Ok(Self {
            action: fields.action,
            actor: fields.actor,
            vehicle: fields.vehicle,
            target,
            locked,
        })
    }
}

/// Shared arguments with the action and part names borrowed from the input.
struct Fields<'a> {
    /// Nonzero timed action reference.
    action: ActionId,
    /// Claimed online identity of the primary player.
    actor: OnlineId,
    /// Vehicle named by the part and any explicit vehicle argument.
    vehicle: VehicleId,
    /// Checked action type, still to be paired with the part.
    kind: &'a str,
    /// Script name from the part argument.
    part: &'a str,
}

/// Validates both door request shapes without allocating script arguments.
impl<'a> Fields<'a> {
    /// Returns the target state for a three-argument door operation.
    ///
    /// # Errors
    ///
    /// Rejects a distinct operation such as unlocking the trunk.
    fn open(&self) -> Result<bool, Error> {
        match self.kind {
            "ISOpenVehicleDoor" => Ok(true),
            "ISCloseVehicleDoor" => Ok(false),
            _ => Err(Error::Field),
        }
    }

    /// Reads a complete request from `body` and retains its two UTF identifiers.
    ///
    /// # Errors
    ///
    /// Rejects unknown shapes, invalid IDs, inconsistent arguments and trailing data.
    fn read(body: &'a [u8]) -> Result<Self, Error> {
        let [0x86, 0, 122, reference @ 1..=255, 1, 0, 0, fields @ ..] = body else {
            return Err(Error::Message);
        };
        let mut r = Reader(fields);
        let kind = r.text()?;
        let count = match kind {
            "ISLockVehicleDoor" | "ISUnlockVehicleDoor" => 2,
            "ISOpenVehicleDoor" | "ISCloseVehicleDoor" => 3,
            _ => return Err(Error::Message),
        };
        if !r.text()?.is_empty() || r.int()? != count {
            return Err(Error::Field);
        }
        argument(&mut r, "character", 8)?;
        let actor = OnlineId(i16::from_be_bytes(take(&mut r.0)?));
        if !(0..1024).contains(&actor.0) || take::<1>(&mut r.0)? != [0] {
            return Err(Error::Index);
        }
        let explicit = if count == 3 {
            argument(&mut r, "vehicle", 12)?;
            Some(VehicleId(i16::from_be_bytes(take(&mut r.0)?)))
        } else {
            None
        };
        argument(&mut r, "part", 11)?;
        let vehicle = VehicleId(i16::from_be_bytes(take(&mut r.0)?));
        if !(0..i16::MAX).contains(&vehicle.0) || explicit.is_some_and(|id| id != vehicle) {
            return Err(Error::Index);
        }
        let part = r.text()?;
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(Self {
            action: ActionId(*reference),
            actor,
            vehicle,
            kind,
            part,
        })
    }
}

/// Checks the next UTF `key` and value `tag` in the network table in `r`.
///
/// # Errors
///
/// Rejects a missing, differently typed or unexpected argument.
fn argument(r: &mut Reader<'_>, key: &str, tag: u8) -> Result<(), Error> {
    if take::<1>(&mut r.0)? != [1] || r.text()? != key || take::<1>(&mut r.0)? != [tag] {
        return Err(Error::Field);
    }
    Ok(())
}
