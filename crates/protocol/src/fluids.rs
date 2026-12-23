//! Source-derived version-253 liquid components for item messages 136 and 149.
//!
//! The caller handles the enclosing presence flag and checks the authoritative
//! item definition. These bytes cannot establish a transfer or a valid balance.
//! The component has no embedded version or length. Compatibility with fluid
//! traffic remains unverified.
//!
//! # Examples
//!
//! ```
//! use protocol::fluids::{Fluid, FluidContainer};
//! let bytes = [0, 0x46, 1, 1, 0x3f, 0, 0, 0];
//! let water = FluidContainer::decode(&bytes)?;
//! assert_eq!(water.capacity, 1.0);
//! assert!(water.can_player_empty);
//! assert_eq!(water.contents.first().map(|p| p.fluid), Some(Fluid::Water));
//! assert_eq!(water.encode()?, bytes);
//! # Ok::<(), protocol::fluids::Error>(())
//! ```

/// Supported built-in fluid identities. See the [module example](crate::fluids).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Fluid {
    /// Ordinary water.
    Water = 1,
    /// Petrol in an item component, independent of vehicle tank units.
    Petrol = 2,
    /// Water carrying the distinct tainted fluid identity.
    TaintedWater = 4,
}

/// One constituent in saved mixture order. See the [module example](crate::fluids).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Portion {
    /// Built-in identity, unique within this component.
    pub fluid: Fluid,
    /// Optional compact red, green and blue bytes, preserved without conversion.
    pub color: Option<[u8; 3]>,
    /// Positive volume in litres.
    pub amount: f32,
}

/// Unfiltered container with the default name. See the [module example](crate::fluids).
#[derive(Clone, Debug, PartialEq)]
pub struct FluidContainer {
    /// Maximum volume in litres, at least 0.05.
    pub capacity: f32,
    /// Zero to three distinct constituents, retaining the sender's order.
    pub contents: Vec<Portion>,
    /// Whether the container refuses additional input.
    pub input_locked: bool,
    /// Whether a player may empty the container.
    pub can_player_empty: bool,
    /// Whether the displayed amount is hidden.
    pub hidden_amount: bool,
    /// Positive rain collection setting in game units when present.
    pub rain_catcher: Option<f32>,
}

/// Failure to read or write a [fluid component](crate::fluids).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Truncated fields, excessive counts or bytes after a complete component.
    #[error("invalid fluid component length")]
    Length,
    /// Inconsistent flags, repeated types, invalid amounts or a capacity violation.
    #[error("invalid fluid component fields")]
    Field,
    /// Filters, custom names, unknown types or extensions outside this subset.
    #[error("unsupported fluid component variant")]
    Unsupported,
}

/// Consumes one fixed-width field from `input` in wire order.
///
/// # Errors
///
/// Returns [`Error::Length`] without advancing when fewer than `N` bytes remain.
fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], Error> {
    crate::login::take(input).map_err(|_| Error::Length)
}

/// Canonical component framing and local validation for supported built-in fluids.
impl FluidContainer {
    /// Checks the shared read and write constraints before publishing any result.
    ///
    /// # Errors
    ///
    /// Rejects excessive counts, duplicate types, invalid numbers and overfilling.
    fn validate(&self) -> Result<(), Error> {
        if self.contents.len() > 3 {
            return Err(Error::Length);
        }
        if !self.capacity.is_finite()
            || self.capacity < 0.05
            || self
                .rain_catcher
                .is_some_and(|v| !v.is_finite() || v <= 0.0)
        {
            return Err(Error::Field);
        }
        let mut seen = 0;
        let mut amounts = [0.0_f32; 3];
        for (portion, amount) in self.contents.iter().zip(&mut amounts) {
            let id = portion.fluid as u8;
            if seen & id != 0 || !portion.amount.is_finite() || portion.amount <= 0.0 {
                return Err(Error::Field);
            }
            seen |= id;
            *amount = portion.amount;
        }
        // Debit large portions first so a tiny excess cannot round into a full tank.
        amounts.sort_unstable_by(|a, b| b.total_cmp(a));
        let mut free = f64::from(self.capacity);
        for amount in amounts {
            free -= f64::from(amount);
            if free < 0.0 {
                return Err(Error::Field);
            }
        }
        Ok(())
    }

    /// Reads one component at the start of `input` and returns the untouched suffix.
    ///
    /// The caller validates the remainder against the enclosing packet layout.
    ///
    /// # Errors
    ///
    /// Rejects unsupported or inconsistent flags, malformed constituents, excessive
    /// counts, missing fields and violations of the local amount constraints.
    pub(crate) fn prefix(mut input: &[u8]) -> Result<(Self, &[u8]), Error> {
        let mask = u16::from_be_bytes(take(&mut input)?);
        if mask & !0x0367 != 0 {
            return Err(Error::Unsupported);
        }
        let capacity = if mask & 1 == 0 {
            1.0
        } else {
            let value = f32::from_be_bytes(take(&mut input)?);
            if value == 1.0 {
                return Err(Error::Field);
            }
            value
        };
        let count = match mask & 6 {
            0 => 0,
            6 => 1,
            2 => {
                let [n] = take(&mut input)?;
                if !(2..=3).contains(&n) {
                    return Err(Error::Length);
                }
                usize::from(n)
            }
            _ => return Err(Error::Field),
        };
        if input.len() < count * 6 {
            return Err(Error::Length);
        }
        let mut contents = Vec::with_capacity(count);
        for _ in 0..count {
            let [flags, id] = take(&mut input)?;
            let fluid = match id {
                1 => Fluid::Water,
                2 => Fluid::Petrol,
                4 => Fluid::TaintedWater,
                _ => return Err(Error::Unsupported),
            };
            let color = match flags {
                1 => None,
                5 => Some(take(&mut input)?),
                _ => return Err(Error::Unsupported),
            };
            let amount = f32::from_be_bytes(take(&mut input)?);
            contents.push(Portion {
                fluid,
                color,
                amount,
            });
        }
        let value = Self {
            capacity,
            contents,
            input_locked: mask & 32 != 0,
            can_player_empty: mask & 64 != 0,
            hidden_amount: mask & 256 != 0,
            rain_catcher: if mask & 512 != 0 {
                Some(f32::from_be_bytes(take(&mut input)?))
            } else {
                None
            },
        };
        value.validate()?;
        Ok((value, input))
    }

    /// Decodes exactly one version-253 component in `bytes` without packet framing.
    ///
    /// See the [module example](crate::fluids).
    ///
    /// # Errors
    ///
    /// Rejects truncation, trailing bytes, unsupported variants, noncanonical
    /// fields, duplicates, invalid quantities and overfilled containers.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let (value, rest) = Self::prefix(bytes)?;
        if !rest.is_empty() {
            return Err(Error::Length);
        }
        Ok(value)
    }

    /// Writes a validated component without a presence flag or outer packet.
    ///
    /// Returns at most 38 bytes. See the [module example](crate::fluids).
    ///
    /// # Errors
    ///
    /// Rejects more than three entries, duplicate fluids, nonfinite or invalid
    /// quantities and excess total volume before emitting any bytes.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let count = u8::try_from(self.contents.len()).map_err(|_| Error::Length)?;
        let contents = match count {
            0 => 0,
            1 => 6,
            _ => 2,
        };
        let mask = contents
            | u16::from(self.capacity != 1.0)
            | (u16::from(self.input_locked) << 5)
            | (u16::from(self.can_player_empty) << 6)
            | (u16::from(self.hidden_amount) << 8)
            | (u16::from(self.rain_catcher.is_some()) << 9);
        let mut out = Vec::with_capacity(38);
        out.extend(mask.to_be_bytes());
        if self.capacity != 1.0 {
            out.extend(self.capacity.to_be_bytes());
        }
        if count > 1 {
            out.push(count);
        }
        for portion in &self.contents {
            out.push(if portion.color.is_some() { 5 } else { 1 });
            out.push(portion.fluid as u8);
            if let Some(rgb) = portion.color {
                out.extend(rgb);
            }
            out.extend(portion.amount.to_be_bytes());
        }
        if let Some(setting) = self.rain_catcher {
            out.extend(setting.to_be_bytes());
        }
        Ok(out)
    }
}
