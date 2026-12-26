//! Primary-slot engine requests in client IDs 122 and 198.
//!
//! The vehicle is implicit. The caller must match the actor to the current
//! session, resolve its driver seat and verify the vehicle's current state.
//!
//! # Examples
//!
//! ```
//! use protocol::vehicles::ignition::{Operation, Request};
//! let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/engine-off.bin"));
//! let request = Request::decode(body)?;
//! assert_eq!(request.operation, Operation::ShutOff);
//! assert_eq!(request.actor.0, 4);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::{
    connected::OnlineId,
    create::Reader,
    equipment::ActionId,
    login::{Error, take},
};

/// A driver's requested operation. See [Request].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    /// Attempt to start the current vehicle's engine.
    Start,
    /// Request a manual shutdown.
    ShutOff,
}

/// A validated request shape with untrusted identity. See the [module example](crate::vehicles::ignition).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    /// Nonzero reference in this session's timed action sequence.
    pub action: ActionId,
    /// Claimed OnlineID in the sole character argument.
    pub actor: OnlineId,
    /// Requested action, independent of the eventual engine state.
    pub operation: Operation,
}

/// Strict reader for the two captured driver requests.
impl Request {
    /// Decodes one complete client `body`. See the [module example](crate::vehicles::ignition).
    ///
    /// # Errors
    ///
    /// Rejects wrong envelopes, nonprimary slots, zero references, unknown
    /// actions, invalid player IDs and missing, extra or mistyped arguments.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let [0x86, 0, 122, reference @ 1..=255, 1, 0, 0, fields @ ..] = body else {
            return Err(Error::Message);
        };
        let mut r = Reader(fields);
        let operation = match r.text()? {
            "ISStartVehicleEngine" => Operation::Start,
            "ISShutOffVehicleEngine" => Operation::ShutOff,
            _ => return Err(Error::Message),
        };
        if !r.text()?.is_empty()
            || r.int()? != 1
            || take::<1>(&mut r.0)? != [1]
            || r.text()? != "character"
            || take::<1>(&mut r.0)? != [8]
        {
            return Err(Error::Field);
        }
        let actor = OnlineId(i16::from_be_bytes(take(&mut r.0)?));
        if !(0..1024).contains(&actor.0) || take::<1>(&mut r.0)? != [0] {
            return Err(Error::Index);
        }
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(Self {
            action: ActionId(*reference),
            actor,
            operation,
        })
    }
}

/// Identifies the primary vehicle start command in a complete client `body`.
///
/// Every field is fixed, including both UTF lengths, the local slot and the
/// absence of a parameter table. No other module is evaluated.
///
/// # Examples
///
/// ```
/// use protocol::vehicles::ignition::start_command;
/// assert!(start_command(b"\x86\x00\xc6\x00\x00\x07vehicle\x00\x0bstartEngine\x00"));
/// ```
pub fn start_command(body: &[u8]) -> bool {
    body == b"\x86\x00\xc6\x00\x00\x07vehicle\x00\x0bstartEngine\x00"
}
