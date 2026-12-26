//! Primary-slot heater commands and the saved settings shared by IDs 69 and 70.
//!
//! The vehicle is implicit. The caller verifies the current actor, seat,
//! power source and active engine phase before accepting a change.
//!
//! # Examples
//!
//! ```
//! use protocol::{objects::VehicleId, vehicles::{heater::{Heater, command}, updates::Update}};
//! let sample = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
//!     "/tests/fixtures/vehicles/heater-command.bin"));
//! let setting = command(sample).ok_or(protocol::login::Error::Message)?;
//! assert_eq!(setting, Heater { active: true, temperature: 0 });
//! assert!(setting.is_valid());
//! let car = Update::new(VehicleId(3), [50.5, 65.5, 0.33306]);
//! assert_eq!(car.encode_heater(setting)?.len(), 67);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::login::Error;

/// Relative positions supplied by the stock climate dial, in ascending order.
const SETTINGS: [i8; 7] = [-25, -15, -8, 0, 8, 15, 25];

/// Byte length of the two-key saved table, excluding any outer framing.
pub(super) const TABLE_BYTES: u16 = 38;

/// Desired heater settings, independent of cabin temperature and engine state.
///
/// The default is off with a neutral dial. See the [module example](self).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heater {
    /// Requested power state. Repeating the same setting never inverts it.
    pub active: bool,
    /// Relative dial position, one of −25, −15, −8, 0, 8, 15 and 25.
    pub temperature: i8,
}

/// Validates the dial and writes a single complete component table.
impl Heater {
    /// Returns whether this setting matches a selectable position.
    ///
    /// Both switch states allow the same positions. See the [module example](self).
    pub fn is_valid(self) -> bool {
        SETTINGS.contains(&self.temperature)
    }

    /// Appends a version-253 table to `out` without lengths or end markers.
    ///
    /// # Errors
    ///
    /// An unsupported dial position leaves `out` unchanged.
    pub(super) fn write(self, out: &mut Vec<u8>) -> Result<(), Error> {
        if !self.is_valid() {
            return Err(Error::Field);
        }
        out.extend(2_i32.to_be_bytes());
        out.extend(b"\x00\x00\x0btemperature\x01");
        out.extend(f64::from(self.temperature).to_be_bytes());
        out.extend(b"\x00\x00\x06active\x03");
        out.push(u8::from(self.active));
        Ok(())
    }
}

/// Reads the complete ID 198 `body` in the observed power-then-dial order.
///
/// Returns the requested settings or nothing for other commands, slots,
/// noncanonical values, missing fields or extra bytes. The exact numeric
/// comparison rejects fractional, nonfinite and unlisted values before
/// conversion. See the [module example](self).
pub fn command(body: &[u8]) -> Option<Heater> {
    let args = body
        .strip_prefix(b"\x86\x00\xc6\x00\x00\x07vehicle\x00\x0ctoggleHeater")?
        .strip_prefix(b"\x01\x00\x00\x00\x02\x00\x00\x02on\x03")?;
    let [on @ 0..=1, rest @ ..] = args else {
        return None;
    };
    let bytes = rest.strip_prefix(b"\x00\x00\x04temp\x01")?;
    let temperature = SETTINGS
        .into_iter()
        .find(|&v| f64::from(v).to_be_bytes() == bytes)?;
    Some(Heater {
        active: *on == 1,
        temperature,
    })
}
