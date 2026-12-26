//! Primary driver's brake light switch in client command ID 198.
//!
//! The vehicle is implicit. The tick owner must verify the active driver
//! before projecting any change with [super::updates::Update::encode_stoplights].

/// Returns the requested switch state in a complete client `body`.
///
/// Only slot zero, the exact module and command, and one boolean argument
/// named `on` are accepted. Returns `None` for every other shape without
/// decoding or evaluating a general command table.
///
/// # Examples
///
/// ```
/// use protocol::vehicles::stoplights::command;
/// let request = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
///     "/tests/fixtures/vehicles/stoplights-off-command.bin"));
/// assert_eq!(command(request), Some(false));
/// ```
pub fn command(body: &[u8]) -> Option<bool> {
    super::signals::switch(body, b"setStoplightsOn")
}
