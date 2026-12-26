//! Strict primary-slot ID 198 vehicle light and horn commands.
//!
//! The vehicle is implicit. The caller verifies the current driver's
//! session and evaluates battery charge before changing vehicle state.
//!
//! # Examples
//!
//! ```
//! use protocol::vehicles::signals::{headlights, horn};
//! let lights = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/headlights-on-command.bin"));
//! assert_eq!(headlights(lights), Some(true));
//! let stop = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/horn-stop-command.bin"));
//! assert_eq!(horn(stop), Some(false));
//! ```

/// Complete game command prefix up to and including the module name.
const VEHICLE: &[u8] = b"\x86\x00\xc6\x00\x00\x07vehicle";

/// Reads the sole `on` boolean for a 15-byte light switch command `name`.
///
/// Returns the new state, or `None` if any field in `body` differs.
pub(super) fn switch(body: &[u8], name: &[u8; 15]) -> Option<bool> {
    let value = body
        .strip_prefix(VEHICLE)?
        .strip_prefix(b"\x00\x0f")?
        .strip_prefix(name)?
        .strip_prefix(b"\x01\x00\x00\x00\x01\x00\x00\x02on\x03")?;
    match value {
        [0] => Some(false),
        [1] => Some(true),
        _ => None,
    }
}

/// Reads a headlight switch request from the complete client `body`.
///
/// Returns the requested switch state or `None` for any other command,
/// malformed argument or trailing data. See the [module example](self).
pub fn headlights(body: &[u8]) -> Option<bool> {
    switch(body, b"setHeadlightsOn")
}

/// Reads a horn transition from the complete client `body`.
///
/// Returns true for start, false for stop and `None` for any other shape.
/// See the [module example](self).
pub fn horn(body: &[u8]) -> Option<bool> {
    let state = body
        .strip_prefix(VEHICLE)?
        .strip_prefix(b"\x00\x06onHorn\x01\x00\x00\x00\x01\x00\x00\x05state\x00")?;
    match state {
        b"\x00\x05start" => Some(true),
        b"\x00\x04stop" => Some(false),
        _ => None,
    }
}
