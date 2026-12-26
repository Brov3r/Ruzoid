//! Server IDs 69 and 70 for stationary ground-level wrecks.
//!
//! The position and rotation are repeated in the version-253 save and
//! interpolation block. The encoder has no dependency on game files.
//!
//! # Examples
//!
//! ```
//! use protocol::{objects::VehicleId, vehicles::wrecks::{Model, Wreck}};
//! let wreck = Wreck {
//!     id: VehicleId(7), model: Model::Suv, position: [10.5, 20.5],
//!     rotation: [-0.6, 0.8], color: [0.2, 0.5, 0.6],
//!     key_id: 17, mechanical_id: 23,
//! };
//! assert_eq!(wreck.encode()?.len(), 320);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::{login::Error, objects::VehicleId, world::Writer};

/// Encodes an empty passenger update for the published wreck `id` at tile `position`.
///
/// The caller checks that the saved model has zero passenger slots before
/// using this form. Physics height matches [Wreck::encode].
///
/// # Errors
///
/// Rejects invalid vehicle indices and nonfinite or out-of-world coordinates.
///
/// # Examples
///
/// ```
/// use protocol::{objects::VehicleId, vehicles::wrecks::empty_passengers};
/// let body = empty_passengers(VehicleId(228), [10_760.743, 10_522.022])?;
/// assert_eq!(&body, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
///     "/tests/fixtures/vehicles/no-places.bin")));
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn empty_passengers(id: VehicleId, position: [f32; 2]) -> Result<[u8; 22], Error> {
    if !(0..i16::MAX).contains(&id.0) || !position.iter().all(|v| (0.0..65536.0).contains(v)) {
        return Err(Error::Field);
    }
    let mut body = [0; 22];
    body[..3].copy_from_slice(&[0x86, 0, 70]);
    body[3..5].copy_from_slice(&id.0.to_be_bytes());
    body[5..9].copy_from_slice(&position[0].to_be_bytes());
    body[9..13].copy_from_slice(&position[1].to_be_bytes());
    body[13..17].copy_from_slice(&0.1_f32.to_be_bytes());
    body[17..].copy_from_slice(&[0x40, 0, 0, 0, 255]);
    Ok(body)
}

/// A script with its observed skin and no parts or passenger slots. See [`Wreck`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    /// Burnt SUV, skin zero.
    Suv,
    /// Burnt special pickup, skin two.
    PickupSpecial,
    /// North-facing burnt pickup van, skin zero and full rust.
    PickupVan,
    /// West-facing burnt normal car, skin zero and no rust.
    CarNormal,
}

/// Complete persistent fields for a [parked wreck](crate::vehicles::wrecks).
#[derive(Clone, Copy, Debug)]
pub struct Wreck {
    /// Vehicle table index, 0 through 32,766.
    pub id: VehicleId,
    /// Supported script and skin.
    pub model: Model,
    /// World X and Y in tiles. The saved floor is zero.
    pub position: [f32; 2],
    /// Y and W of a normalized quaternion, with X and Z zero.
    pub rotation: [f32; 2],
    /// Hue, saturation and value in the unit interval.
    pub color: [f32; 3],
    /// Nonnegative key identity. No physical key is present.
    pub key_id: i32,
    /// Nonnegative mechanical identity.
    pub mechanical_id: i32,
}

/// Stateless full publication for the verified wreck variants.
impl Wreck {
    /// Encodes the complete reliable ordered channel-zero game body.
    ///
    /// The static transform uses physics height 0.1 and server authority.
    /// No bytes follow the interpolation marker. See the [module example](self).
    ///
    /// # Errors
    ///
    /// Rejects invalid IDs, coordinates outside `[0, 65536)`, nonfinite fields,
    /// invalid colors and rotations whose squared norm differs from one
    /// by more than 0.00001.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        let [qy, qw] = self.rotation;
        if !(0..i16::MAX).contains(&self.id.0)
            || self.key_id < 0
            || self.mechanical_id < 0
            || !self.position.iter().all(|n| (0.0..65536.0).contains(n))
            || !self.color.iter().all(|n| (0.0..=1.0).contains(n))
            || !self.rotation.iter().all(|n| (-1.0..=1.0).contains(n))
            || (qy * qy + qw * qw - 1.0).abs() > 0.00001
        {
            return Err(Error::Field);
        }
        // The saved facing and movement history are independent of current motion.
        let (script, skin, direction, rust, moved) = match self.model {
            Model::Suv => ("Base.SUVBurnt", 0, 2, 1.0_f32, false),
            Model::PickupSpecial => ("Base.PickupSpecialBurnt", 2, 2, 1.0, false),
            Model::PickupVan => ("Base.PickUpVanBurnt", 0, 0, 1.0, true),
            Model::CarNormal => ("Base.CarNormalBurnt", 0, 2, 0.0, true),
        };
        let [x, y] = self.position;
        let mut out = Writer(Vec::with_capacity(307 + script.len()));
        let position = [x, y, 0.1_f32].map(f32::to_be_bytes);
        let rotation = [0.0, qy, 0.0, qw].map(f32::to_be_bytes);
        out.0.extend([0x86, 0, 69]);
        out.0.extend(self.id.0.to_be_bytes());
        out.0.extend(position.into_iter().flatten());

        // The moving-object save alone clamps coordinates inside the tile.
        let [sx, sy] = self
            .position
            .map(|v| v.clamp(v.floor() + 0.0005, v.floor() + 1.0 - 0.0005));
        out.0.extend([1, 33]);
        out.0.extend(
            [64.0, 192.0, sx, sy, 0.0]
                .into_iter()
                .flat_map(f32::to_be_bytes),
        );
        out.int(direction);
        out.0.push(0);
        out.0.extend(0.1_f32.to_be_bytes());
        out.0.extend(rotation.into_iter().flatten());
        out.utf(script)?;
        out.int(skin);
        out.0.push(0);
        for value in [100, 100, 100, 100, 0, 0, self.key_id] {
            out.int(value);
        }
        // Created, with no active signals, lightbar, parts or key states.
        out.0.extend([0, 0, 1, 0, 0, 0, 0]);
        out.0.extend(0_i16.to_be_bytes());
        out.0.extend([0; 4]);
        out.0.extend(rust.to_be_bytes());
        out.0
            .extend(self.color.into_iter().flat_map(f32::to_be_bytes));
        out.int(0);
        out.0.extend(self.id.0.to_be_bytes());
        out.int(self.mechanical_id);
        out.0.push(0);
        out.0.extend(0.0_f64.to_be_bytes());
        out.utf("")?;
        out.0.extend(0.0_f64.to_be_bytes());
        // No key object, blood, tow link, regulator or cargo extension.
        out.0.extend([0; 3]);
        out.int(-1);
        out.0.extend(0.0_f32.to_be_bytes());
        out.0.extend([0, u8::from(moved), 0]);
        out.int(1);
        out.0.push(0);

        // Server authority. The four zeroed wheel samples are present even
        // though the wreck has no installed wheel parts.
        out.int(0);
        out.0.extend((-1_i16).to_be_bytes());
        out.0.extend(122_i16.to_be_bytes());
        out.0.extend(0_i64.to_be_bytes());
        out.0.extend(position.into_iter().flatten());
        out.0.extend(rotation.into_iter().flatten());
        out.0.extend([0; 5 * 4]);
        out.0.extend(4_i16.to_be_bytes());
        out.0.extend([0; 4 * 4 * 4]);
        out.0.push(255);
        Ok(out.0)
    }
}
