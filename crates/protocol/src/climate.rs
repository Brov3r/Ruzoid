//! Server lighting and dry weather in a Build 42 climate snapshot.
//!
//! The client interpolates these values independently of the clock. The
//! caller supplies the same world conditions to every joining player.
//!
//! # Examples
//!
//! Encode a mild, clear day with a warmer exterior tint.
//!
//! ```
//! use protocol::climate::{Error, Snapshot};
//!
//! let day = Snapshot {
//!     desaturation: 0.0,
//!     global_light_intensity: 0.5,
//!     night_strength: 0.0,
//!     precipitation_intensity: 0.0,
//!     temperature: 20.0,
//!     fog_intensity: 0.0,
//!     wind_intensity: 0.1,
//!     wind_angle_intensity: -0.2,
//!     cloud_intensity: 0.1,
//!     ambient: 0.8,
//!     view_distance: 70.0,
//!     daylight_strength: 0.9,
//!     humidity: 0.4,
//!     global_light: [0.4, 0.4, 0.4, 0.3, 0.7, 0.65, 0.6, 0.5],
//!     fog_color: [1.0; 8],
//!     air_mass: 0.0,
//!     air_mass_daily: 0.0,
//!     air_mass_temperature: 0.0,
//!     wind_power: 0.1,
//!     day_do_fog: false,
//!     day_fog_strength: 0.0,
//! };
//! let message = day.encode()?;
//! assert_eq!(message.len(), 152);
//! assert_eq!(&message[..4], &[0x86, 0, 191, 0]);
//! # Ok::<(), Error>(())
//! ```

/// A reading is outside the supported dry climate range.
///
/// See the [module example](crate::climate) for a valid set of readings.
#[derive(Debug, thiserror::Error)]
#[error("invalid or unsupported dry climate observation")]
pub struct Error;

/// Shared weather and lighting at one instant without snow or an active storm.
///
/// All readings must be finite. Intensities, strengths, fractions and color
/// components range from zero to one unless specified otherwise. See the
/// [module example](crate::climate) for a complete set of values.
#[derive(Debug, Clone, Copy)]
pub struct Snapshot {
    /// Fraction of color removed by atmospheric effects.
    pub desaturation: f32,
    /// Intensity of the global light.
    pub global_light_intensity: f32,
    /// Strength of the nighttime effect.
    pub night_strength: f32,
    /// Precipitation intensity, always zero for this dry variant.
    pub precipitation_intensity: f32,
    /// Air temperature in degrees Celsius from −80 through 80.
    pub temperature: f32,
    /// Current fog intensity.
    pub fog_intensity: f32,
    /// Current wind intensity.
    pub wind_intensity: f32,
    /// Signed wind angle intensity from −1 through 1.
    pub wind_angle_intensity: f32,
    /// Current cloud intensity.
    pub cloud_intensity: f32,
    /// Ambient illumination before local player adjustments.
    pub ambient: f32,
    /// Client visibility distance from 0 through 100.
    pub view_distance: f32,
    /// Daylight strength used for vision and shading.
    pub daylight_strength: f32,
    /// Relative humidity as a fraction.
    pub humidity: f32,
    /// Global light tint in interior RGBA then exterior RGBA order.
    pub global_light: [f32; 8],
    /// Fog tint in interior RGBA then exterior RGBA order.
    pub fog_color: [f32; 8],
    /// Signed current air mass reading.
    pub air_mass: f32,
    /// Daily air mass reading.
    pub air_mass_daily: f32,
    /// Air mass temperature parameter independent of the air temperature.
    pub air_mass_temperature: f32,
    /// Current wind power as a fraction.
    pub wind_power: f32,
    /// Whether fog is enabled for the day.
    pub day_do_fog: bool,
    /// Daily fog strength, transmitted even when fog is disabled.
    pub day_fog_strength: f32,
}

/// Encoding for the initial snapshot and subsequent updates.
impl Snapshot {
    /// Returns an owned 152-byte game envelope for reliable unordered delivery.
    ///
    /// The packet includes both color groups and the inactive weather period
    /// marker. See the [module example](crate::climate).
    ///
    /// # Errors
    ///
    /// Returns [`Error`] without producing a packet if a reading is nonfinite,
    /// outside its documented range or would require precipitation.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let normalized = [
            self.desaturation,
            self.global_light_intensity,
            self.night_strength,
            self.fog_intensity,
            self.wind_intensity,
            self.cloud_intensity,
            self.ambient,
            self.daylight_strength,
            self.humidity,
            self.wind_power,
            self.day_fog_strength,
        ];
        let air = [
            self.air_mass,
            self.air_mass_daily,
            self.air_mass_temperature,
        ];
        if self.precipitation_intensity != 0.0
            || !(-80.0..=80.0).contains(&self.temperature)
            || !(-1.0..=1.0).contains(&self.wind_angle_intensity)
            || !(0.0..=100.0).contains(&self.view_distance)
            || !air.iter().all(|value| value.is_finite())
            || !normalized
                .iter()
                .chain(&self.global_light)
                .chain(&self.fog_color)
                .all(|value| (0.0..=1.0).contains(value))
        {
            return Err(Error);
        }

        let readings = [
            self.desaturation,
            self.global_light_intensity,
            self.night_strength,
            self.precipitation_intensity,
            self.temperature,
            self.fog_intensity,
            self.wind_intensity,
            self.wind_angle_intensity,
            self.cloud_intensity,
            self.ambient,
            self.view_distance,
            self.daylight_strength,
            self.humidity,
        ];
        let mut packet = Vec::with_capacity(152);
        packet.extend([0x86, 0, 191, 0]);
        for value in readings
            .into_iter()
            .chain(self.global_light)
            .chain(self.fog_color)
        {
            packet.extend(value.to_be_bytes());
        }
        packet.push(0); // No snowfall.
        for value in air.into_iter().chain([0.0, 0.0, self.wind_power]) {
            // Both the snow fraction and snow strength are zero.
            packet.extend(value.to_be_bytes());
        }
        packet.push(u8::from(self.day_do_fog));
        packet.extend(self.day_fog_strength.to_be_bytes());
        packet.extend([0, 0]); // No winter sprites or active weather period.
        Ok(packet)
    }
}
