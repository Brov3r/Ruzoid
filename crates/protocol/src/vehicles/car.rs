//! Complete ID 69 publication for a stationary, repaired Base.CarNormal.
//!
//! The caller reserves 41 item identities and resolves the full keys in
//! [ITEM_TYPES] against its world dictionary. This encoder creates no keys
//! or loose inventory and never reads a saved vehicle or a client report.
//!
//! # Examples
//!
//! ```
//! use protocol::{equipment::ItemId, objects::VehicleId, vehicles::car::{Car, ITEM_TYPES}};
//! let car = Car {
//!     id: VehicleId(3), position: [50.5, 65.5], rotation: [1., 0.],
//!     color: [0.2, 0.4, 0.8], key_id: 17, mechanical_id: 21,
//!     first_item: ItemId(2000), fuel: 20., engine_running: true, hotwired: true,
//!     doors_open: [false; 4], passengers: [None; 4], driver_authority: None,
//! };
//! // This example world assigns consecutive indices to the required types.
//! let body = car.encode(|key| {
//!     let index = ITEM_TYPES.iter().position(|name| *name == key)?;
//!     i16::try_from(index).ok()
//! })?;
//! assert!(body.starts_with(&[0x86, 0, 69, 0, 3]));
//! let switches = protocol::vehicles::car::Switches {
//!     headlights: true, ..Default::default()
//! };
//! let lit = car.encode_with_switches(
//!     |key| i16::try_from(ITEM_TYPES.iter().position(|name| *name == key)?).ok(),
//!     1.0, switches,
//! )?;
//! assert_eq!(lit[114], 1);
//! let empty = [protocol::vehicles::car::Cargo::default(); 6];
//! let save = car.encode_with_cargo(
//!     |key| i16::try_from(ITEM_TYPES.iter().position(|name| *name == key)?).ok(),
//!     1.0, switches, empty,
//! )?;
//! assert_eq!(save, lit);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use super::heater::{Heater, TABLE_BYTES};
use crate::{
    connected::OnlineId,
    equipment::{self, Item, ItemId},
    login::Error,
    objects::VehicleId,
    world::Writer,
};

/// Observed ground-level physics height of the stationary model. See [Car].
pub const HEIGHT: f32 = 0.33306;
/// Full repair quality in percent. See [Car].
pub const ENGINE_QUALITY: i32 = 100;
/// Installed modern muffler's loudness at the default multiplier. See [Car].
pub const ENGINE_LOUDNESS: i32 = 32;
/// Script engine force after repair, in game units. See [Car].
pub const ENGINE_POWER: i32 = 4000;
/// Installed normal gas tank capacity in whole fuel units.
const TANK: u8 = 49;
/// Inclusive maximum amount accepted in [Car::fuel].
pub const FUEL_CAPACITY: f32 = TANK as f32;
/// Every script part reserves an instance ID, even when uninstalled. See [Car].
pub const ITEM_SPAN: i32 = 41;
/// Empty projection with the optional battery count and bare heater.
const EMPTY_SAVE: usize = 3700;
/// Maximum total group bytes across all six compartments. See [Car::encode_with_cargo].
///
/// Reserve the longest empty projection and 38 bytes for heater settings.
/// Each direct child consumes its sized record plus the i32 instance count.
pub const MAX_CARGO_BYTES: usize = equipment::LIMIT - EMPTY_SAVE - TABLE_BYTES as usize;
/// Dictionary keys in binding order. See the [module example](self).
pub const ITEM_TYPES: &[&str] = &[
    "Base.TrunkDoor1",
    "Base.NormalTrunk1",
    "Base.NormalCarSeat1",
    "Base.GloveBox1",
    "Base.NormalGasTank1",
    "Base.CarBattery1",
    "Base.ModernCarMuffler1",
    "Base.EngineDoor1",
    "Base.Windshield1",
    "Base.RearWindshield1",
    "Base.FrontWindow1",
    "Base.RearWindow1",
    "Base.FrontCarDoor1",
    "Base.RearCarDoor1",
    "Base.ModernTire1",
    "Base.ModernBrake1",
    "Base.ModernSuspension1",
    "Base.LightBulb",
];

/// Panel and electrical state for [Car::encode_with_switches].
///
/// The default is closed and unlocked with both switches off.
/// See the [module example](crate::vehicles::car).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// Whether the intact hood is open.
    pub hood: bool,
    /// Whether the trunk lid is open.
    pub trunk: bool,
    /// Whether the trunk is locked. Requires a closed lid.
    pub trunk_locked: bool,
    /// Headlight switch, independent of the installed battery's charge.
    pub headlights: bool,
    /// Current horn state. Driver departure releases this switch.
    pub horn: bool,
}

/// Direct contents of one installed compartment. See [Car::encode_with_cargo].
///
/// The caller owns the item records and their fields for the duration
/// of encoding. The default has no items. See the [module example](crate::vehicles::car).
#[derive(Clone, Copy, Default)]
pub struct Cargo<'a> {
    /// Ordered direct children with complete dictionary-backed fields.
    pub items: &'a [Item<'a>],
    /// Sum of unequipped weights before clamping to the base part capacity.
    pub weight: f32,
}

/// World-owned stationary car with four places. See the [module example](self).
#[derive(Clone, Copy, Debug)]
pub struct Car {
    /// Vehicle table index, 0 through 32,766.
    pub id: VehicleId,
    /// Tile X and Y in the loaded world, on floor zero.
    pub position: [f32; 2],
    /// Y and W of the normalized physics quaternion. X and Z are zero.
    pub rotation: [f32; 2],
    /// Hue, saturation and value in the unit interval.
    pub color: [f32; 3],
    /// Nonnegative key identity, independent of physical key possession.
    pub key_id: i32,
    /// Nonnegative vehicle maintenance identity.
    pub mechanical_id: i32,
    /// First positive instance in a contiguous range of [ITEM_SPAN] reserved IDs.
    pub first_item: ItemId,
    /// Remaining tank content in game units, from zero to [FUEL_CAPACITY].
    pub fuel: f32,
    /// Running at idle, independent of occupancy. Requires positive fuel.
    pub engine_running: bool,
    /// Existing intact hotwire, permitting a separate keyless start request.
    pub hotwired: bool,
    /// Unlocked side doors in front-left, front-right, rear-left, rear-right order.
    pub doors_open: [bool; 4],
    /// Distinct online passengers in door order. The first place is the driver.
    pub passengers: [Option<OnlineId>; 4],
    /// Driver controlling physics, if granted. A seated driver can await engine start.
    pub driver_authority: Option<OnlineId>,
}

/// Resolves each required key once against `registry` before serialization.
///
/// # Errors
///
/// Rejects missing, negative or aliased registry indices.
fn bindings(
    mut registry: impl FnMut(&str) -> Option<i16>,
) -> Result<[i16; ITEM_TYPES.len()], Error> {
    let mut ids = [-1; ITEM_TYPES.len()];
    for (index, key) in ITEM_TYPES.iter().enumerate() {
        let id = registry(key).ok_or(Error::Index)?;
        if id < 0 || ids.contains(&id) {
            return Err(Error::Index);
        }
        *ids.get_mut(index).ok_or(Error::Length)? = id;
    }
    Ok(ids)
}

/// Component-specific data in addition to the item and common condition block.
#[derive(Clone, Copy)]
enum Kind<'a> {
    /// No installed item or additional records.
    Bare,
    /// Intrinsic heater with explicitly configured controls.
    Climate(
        /// Both settings are restored together, including an inactive dial.
        Heater,
    ),
    /// Installed item without capacity or further fields.
    Plain,
    /// Explored cargo container with borrowed direct contents.
    Container(
        /// Both the installation and the inventory use this capacity.
        u8,
        /// Previously validated server state of this physical compartment.
        Cargo<'a>,
    ),
    /// The normal gas tank and its matching mod data.
    Tank(
        /// Current amount in game fuel units.
        f32,
    ),
    /// Installed drainable vehicle battery.
    Battery(
        /// Remaining uses in the inclusive range 0 through 100000.
        i32,
    ),
    /// Door or hood with an intact lock.
    Door(
        /// Whether the leaf is open.
        bool,
        /// Whether the lock is engaged.
        bool,
    ),
    /// Closed, intact window or windshield.
    Glass,
    /// Modern tire at full pressure.
    Tire,
    /// Modern brake with script capacity but no content amount.
    Brake,
    /// Modern suspension with script compression and damping.
    Suspension,
    /// Installed bulb with its mounting offset, intensity and reach.
    Lamp(
        /// Offset X and Y, intensity, distance in tiles.
        [f32; 4],
    ),
}

/// Consistent saved item capacity, part metadata and vehicle controls.
impl Kind<'_> {
    /// Returns the installed item's capacity and optional current amount.
    fn capacity(self) -> (Option<i32>, Option<f32>) {
        match self {
            Self::Container(max, cargo) => {
                (Some(i32::from(max)), Some(cargo.weight.min(f32::from(max))))
            }
            Self::Tank(amount) => (Some(i32::from(TANK)), Some(amount)),
            Self::Tire => (Some(40), Some(40.0)),
            Self::Brake => (Some(40), None),
            _ => (None, None),
        }
    }

    /// Appends the sized version-253 item for `registry` and instance `id` to `out`.
    ///
    /// All selected items use their script's maximum condition. Wet cooldown
    /// is zero and the initialized bit is set. Only the battery stores uses.
    fn item(self, out: &mut Writer, registry: i16, id: ItemId) {
        let (max, amount) = self.capacity();
        let uses = match self {
            Self::Battery(n) if n != 1 => Some(n),
            _ => None,
        };
        let extra =
            i32::from(uses.is_some()) + i32::from(amount.is_some()) + i32::from(max.is_some());
        out.int(16 + 4 * extra);
        out.0.extend(registry.to_be_bytes());
        out.0.push(255);
        out.int(id.0);
        out.0
            .push(0x40 | u8::from(uses.is_some()) | (u8::from(amount.is_some()) << 5));
        if let Some(count) = uses {
            out.int(count);
        }
        if let Some(current) = amount {
            out.0.extend(current.to_be_bytes());
        }
        out.int(0x0200_2000 | (i32::from(max.is_some()) << 21));
        out.0.extend(0.0_f32.to_be_bytes());
        if let Some(max) = max {
            out.int(max);
        }
    }

    /// Appends the cargo and content records for part `name` to `out`.
    ///
    /// # Errors
    ///
    /// Rejects names outside the signed UTF length field and invalid
    /// item groups. Discard `out` after failure.
    fn contents(self, out: &mut Writer, name: &str) -> Result<(), Error> {
        if let Self::Container(capacity, cargo) = self {
            out.0.push(1);
            out.utf(name)?;
            out.0.push(1);
            equipment::cargo_items(&mut out.0, cargo.items).map_err(|error| match error {
                equipment::Error::Length => Error::Length,
                _ => Error::Field,
            })?;
            out.0.push(0);
            out.int(i32::from(capacity));
        } else {
            out.0.push(0);
        }
        if let (_, Some(amount)) = self.capacity() {
            out.0.push(1);
            out.int(1);
            out.0.push(0);
            out.utf("contentAmount")?;
            out.0.push(1);
            out.0.extend(f64::from(amount).to_be_bytes());
        } else if let Self::Climate(heater) = self {
            out.0.push(1);
            heater.write(&mut out.0)?;
        } else {
            out.0.push(0);
        }
        Ok(())
    }

    /// Appends device, lamp, door and window options followed by part statistics to `out`.
    ///
    /// Only a lamp consumes the battery-aware `lit` flag.
    fn controls(self, out: &mut Writer, lit: bool) {
        out.0.push(0); // No radio device.
        if let Self::Lamp(geometry) = self {
            out.0.extend([1, u8::from(lit)]);
            out.0
                .extend(geometry.into_iter().flat_map(f32::to_be_bytes));
            out.int(0);
        } else {
            out.0.push(0);
        }
        if let Self::Door(open, locked) = self {
            out.0.extend([1, u8::from(open), u8::from(locked), 0]);
        } else {
            out.0.push(0);
        }
        if matches!(self, Self::Glass) {
            out.0.extend([1, 100, 0]);
        } else {
            out.0.push(0);
        }
        out.int(100);
        let friction = if matches!(self, Self::Tire) {
            1.6_f32
        } else {
            0.0
        };
        out.0.extend(friction.to_be_bytes());
        out.int(0);
        let suspension = match self {
            Self::Bare | Self::Climate(_) => [0.0, 0.0],
            Self::Suspension => [3.83, 2.88],
            _ => [0.6, 0.6],
        };
        out.0
            .extend(suspension.into_iter().flat_map(f32::to_be_bytes));
        out.0.push(0); // No entity extension.
    }
}

/// Builds the game body without retaining dictionary or world references.
impl Car {
    /// Encodes a fully charged vehicle for reliable ordered channel zero using `registry`.
    ///
    /// Each key in [ITEM_TYPES] must resolve to its own world dictionary ID.
    /// See the [module example](self) for a caller-provided resolver.
    ///
    /// # Errors
    ///
    /// Rejects invalid identities or item ranges, missing or aliased bindings,
    /// duplicate passengers, driver disagreement, nonfinite or out-of-range
    /// fields and a running engine without fuel. No partial body is returned.
    pub fn encode(self, registry: impl FnMut(&str) -> Option<i16>) -> Result<Vec<u8>, Error> {
        self.encode_with_charge(registry, 1.0)
    }

    /// Encodes a vehicle with battery fraction `charge` against the supplied `registry`.
    ///
    /// The client uses integer counts. Each count represents 0.00001 of full
    /// charge. See [Self::encode] and the [module example](self).
    ///
    /// # Errors
    ///
    /// Rejects invalid inputs as in [Self::encode] and nonfinite fractions
    /// or values outside the inclusive interval from zero to one.
    pub fn encode_with_charge(
        self,
        registry: impl FnMut(&str) -> Option<i16>,
        charge: f32,
    ) -> Result<Vec<u8>, Error> {
        self.encode_with_panels(registry, charge, false, false)
    }

    /// Encodes the car with independent open states for `hood` and `trunk`.
    ///
    /// The `registry` resolver and battery fraction `charge` follow
    /// [Self::encode_with_charge]. Both panels are installed, unlocked and
    /// intact. See the [module example](self) for a complete vehicle.
    ///
    /// # Errors
    ///
    /// Rejects invalid vehicle state, registry bindings or battery fraction
    /// under the same checks as [Self::encode_with_charge].
    pub fn encode_with_panels(
        self,
        registry: impl FnMut(&str) -> Option<i16>,
        charge: f32,
        hood: bool,
        trunk: bool,
    ) -> Result<Vec<u8>, Error> {
        self.encode_with_trunk_lock(registry, charge, hood, trunk, false)
    }

    /// Publishes an intact hood and a trunk with a separate lock flag.
    ///
    /// `registry`, `charge`, `hood_open` and `trunk_open` follow
    /// [Self::encode_with_panels]. Only the installed trunk door can use
    /// `trunk_locked`. See the [module example](self) for a complete car.
    ///
    /// # Errors
    ///
    /// Rejects a locked open trunk and all failures of [Self::encode_with_panels].
    pub fn encode_with_trunk_lock(
        self,
        registry: impl FnMut(&str) -> Option<i16>,
        charge: f32,
        hood_open: bool,
        trunk_open: bool,
        trunk_locked: bool,
    ) -> Result<Vec<u8>, Error> {
        self.encode_with_switches(
            registry,
            charge,
            Switches {
                hood: hood_open,
                trunk: trunk_open,
                trunk_locked,
                ..Switches::default()
            },
        )
    }

    /// Publishes the installed controls in `switches` resolved against `registry`.
    ///
    /// A positive battery fraction `charge` after rounding to the saved number
    /// of uses powers all four installed bulbs when the headlight switch is on.
    /// The brake indication travels separately through [super::updates::Update::encode_lights].
    /// See the [module example](crate::vehicles::car).
    ///
    /// # Errors
    ///
    /// Rejects an open locked trunk, invalid battery fraction and all vehicle
    /// or dictionary errors from [Self::encode].
    pub fn encode_with_switches(
        self,
        registry: impl FnMut(&str) -> Option<i16>,
        charge: f32,
        switches: Switches,
    ) -> Result<Vec<u8>, Error> {
        self.encode_with_cargo(registry, charge, switches, [Cargo::default(); 6])
    }

    /// Publishes an initial save including the six compartments in `cargo`.
    ///
    /// Order is trunk, four seats in passenger order and glove box.
    /// `registry`, `charge` and `switches` follow [Self::encode_with_switches].
    /// The caller checks item types, access, seating, weights and capacity.
    /// See the [module example](crate::vehicles::car).
    ///
    /// # Errors
    ///
    /// Rejects invalid base state, nonfinite or negative weight, nonzero
    /// weight without items, duplicate or reserved identities, malformed
    /// items, over 32 items per compartment and groups exceeding [MAX_CARGO_BYTES].
    pub fn encode_with_cargo(
        self,
        registry: impl FnMut(&str) -> Option<i16>,
        charge: f32,
        switches: Switches,
        cargo: [Cargo<'_>; 6],
    ) -> Result<Vec<u8>, Error> {
        self.encode_with_climate(registry, charge, switches, cargo, None)
    }

    /// Publishes optional `heater` settings in a full CarNormal update.
    ///
    /// The `registry`, `charge`, `switches` and `cargo` parameters follow
    /// [Self::encode_with_cargo]. Pass `None` for an untouched component.
    /// An inactive configured heater retains its dial on engine shutdown.
    /// See the [module example](crate::vehicles::car).
    ///
    /// # Errors
    ///
    /// Rejects an active heater on this keyless model with its engine off,
    /// an unsupported dial or any invalid base or cargo state.
    pub fn encode_with_climate(
        self,
        registry: impl FnMut(&str) -> Option<i16>,
        charge: f32,
        switches: Switches,
        cargo: [Cargo<'_>; 6],
        heater: Option<Heater>,
    ) -> Result<Vec<u8>, Error> {
        self.validate()?;
        if heater.is_some_and(|h| !h.is_valid() || (h.active && !self.engine_running)) {
            return Err(Error::Field);
        }
        if (switches.trunk && switches.trunk_locked) || !(0.0..=1.0).contains(&charge) {
            return Err(Error::Field);
        }
        // After rounding the validated fraction this is an exact integer in 0..=100000.
        let uses = (charge / 0.00001).round() as i32;
        let size = EMPTY_SAVE
            + self.cargo_size(&cargo)?
            + usize::from(heater.is_some()) * usize::from(TABLE_BYTES);
        let items = bindings(registry)?;
        let [x, y] = self.position;
        let [qy, qw] = self.rotation;
        let position = [x, y, HEIGHT].map(f32::to_be_bytes);
        let rotation = [0.0, qy, 0.0, qw].map(f32::to_be_bytes);
        let mut out = Writer(Vec::with_capacity(size));
        out.0.extend([0x86, 0, 69]);
        out.0.extend(self.id.0.to_be_bytes());
        out.0.extend(position.into_iter().flatten());

        let [sx, sy] = self
            .position
            .map(|v| v.clamp(v.floor() + 0.0005, v.floor() + 1.0 - 0.0005));
        out.0.extend([1, 33]);
        out.0.extend(
            [64.0, 192.0, sx, sy, 0.0]
                .into_iter()
                .flat_map(f32::to_be_bytes),
        );
        out.int(0); // Moving-object direction is independent of the physics transform.
        out.0.push(0);
        out.0.extend(HEIGHT.to_be_bytes());
        out.0.extend(rotation.into_iter().flatten());
        out.utf("Base.CarNormal")?;
        out.int(0);
        out.0.push(u8::from(self.engine_running));
        for value in [
            100,
            100,
            100,
            100,
            ENGINE_LOUDNESS,
            ENGINE_QUALITY,
            self.key_id,
        ] {
            out.int(value);
        }
        // Created without a spawned key, reverse alarm or lightbar.
        out.0.extend([
            0,
            u8::from(switches.headlights),
            1,
            u8::from(switches.horn),
            0,
            0,
            0,
        ]);
        self.parts(&mut out, items, uses, switches, cargo, heater)?;
        self.properties(&mut out)?;

        if let Some(driver) = self.driver_authority {
            out.int(3);
            out.0.extend(driver.0.to_be_bytes());
        } else {
            out.int(0);
            out.0.extend((-1_i16).to_be_bytes());
        }
        // No motion or throttle. An already running engine is at script idle.
        out.0.extend(122_i16.to_be_bytes());
        out.0.extend(0_i64.to_be_bytes());
        out.0.extend(position.into_iter().flatten());
        out.0.extend(rotation.into_iter().flatten());
        out.0.extend([0; 3 * 4]);
        let rpm = if self.engine_running { 750.0_f32 } else { 0.0 };
        out.0.extend(rpm.to_be_bytes());
        out.0.extend(0.0_f32.to_be_bytes());
        out.0.extend(4_i16.to_be_bytes());
        out.0.extend([0; 4 * 4 * 4]);
        out.0.push(255);
        for occupant in self.passengers {
            out.0.extend(occupant.map_or(-1, |id| id.0).to_be_bytes());
        }
        if out.0.len() > equipment::LIMIT {
            return Err(Error::Length);
        }
        Ok(out.0)
    }

    /// Checks weights and identity separation before allocating the save.
    ///
    /// Returns the extra bytes needed for all groups in `cargo`.
    ///
    /// # Errors
    ///
    /// Rejects invalid weights, collisions across compartments or with
    /// installed parts, oversized lists and messages beyond the wire budget.
    fn cargo_size(self, cargo: &[Cargo<'_>; 6]) -> Result<usize, Error> {
        let mut size: usize = 0;
        let first = self.first_item.0;
        let last = first.checked_add(ITEM_SPAN - 1).ok_or(Error::Index)?;
        for (index, slot) in cargo.iter().enumerate() {
            if !slot.weight.is_finite()
                || slot.weight < 0.0
                || (slot.items.is_empty() && slot.weight != 0.0)
            {
                return Err(Error::Field);
            }
            if slot.items.len() > equipment::LIST_LIMIT {
                return Err(Error::Length);
            }
            for item in slot.items {
                if (first..=last).contains(&item.id.0)
                    || cargo
                        .iter()
                        .take(index)
                        .flat_map(|other| other.items)
                        .any(|other| other.id == item.id)
                {
                    return Err(Error::Index);
                }
                // One i32 group count, i32 item length, and seven common item bytes.
                size = size
                    .checked_add(15)
                    .and_then(|n| n.checked_add(item.fields.len()))
                    .filter(|n| *n <= MAX_CARGO_BYTES)
                    .ok_or(Error::Length)?;
            }
        }
        Ok(size)
    }

    /// Checks the complete input before dictionary lookup or allocation.
    ///
    /// # Errors
    ///
    /// Rejects invalid ownership, identifiers, pose, color or fuel state.
    fn validate(self) -> Result<(), Error> {
        if !(0..i16::MAX).contains(&self.id.0)
            || self.key_id < 0
            || self.mechanical_id < 0
            || self.first_item.0 <= 0
            || self.first_item.0.checked_add(ITEM_SPAN - 1).is_none()
            || ((self.engine_running || self.driver_authority.is_some())
                && self.driver_authority != self.passengers[0])
        {
            return Err(Error::Index);
        }
        for passenger in self.passengers.into_iter().flatten() {
            if !(0..1024).contains(&passenger.0)
                || self
                    .passengers
                    .iter()
                    .filter(|id| **id == Some(passenger))
                    .count()
                    != 1
            {
                return Err(Error::Index);
            }
        }
        let [y, w] = self.rotation;
        if !self.position.iter().all(|n| (0.0..65536.0).contains(n))
            || !self.color.iter().all(|n| (0.0..=1.0).contains(n))
            || !self.rotation.iter().all(|n| (-1.0..=1.0).contains(n))
            || (y * y + w * w - 1.0).abs() > 0.00001
            || !(0.0..=FUEL_CAPACITY).contains(&self.fuel)
            || (self.engine_running && self.fuel == 0.0)
        {
            return Err(Error::Field);
        }
        Ok(())
    }

    /// Writes each named script component to `out` using resolved `items` and battery `uses`.
    ///
    /// The states in `switches` affect their installed parts. The six
    /// `cargo` lists are in the same order as the model's compartments.
    /// A configured `heater` adds a saved table to the intrinsic heater part.
    ///
    /// # Errors
    ///
    /// Rejects an unrepresentable part count, instance ID, cargo item or text length.
    fn parts(
        self,
        out: &mut Writer,
        items: [i16; ITEM_TYPES.len()],
        uses: i32,
        switches: Switches,
        cargo: [Cargo<'_>; 6],
        heater: Option<Heater>,
    ) -> Result<(), Error> {
        use Kind::*;
        let [
            trunk_door,
            trunk,
            seat,
            glove,
            tank,
            battery,
            muffler,
            hood,
            front,
            rear,
            front_window,
            rear_window,
            front_door,
            rear_door,
            tire,
            brake,
            strut,
            bulb,
        ] = items;
        let [fl, fr, rl, rr] = self.doors_open;
        let [bed, seat_fl, seat_fr, seat_rl, seat_rr, box_items] = cargo;
        let parts = [
            (
                "TrunkDoor",
                Some(trunk_door),
                Door(switches.trunk, switches.trunk_locked),
            ),
            ("TruckBed", Some(trunk), Container(55, bed)),
            ("SeatFrontLeft", Some(seat), Container(20, seat_fl)),
            ("SeatFrontRight", Some(seat), Container(20, seat_fr)),
            ("SeatRearLeft", Some(seat), Container(20, seat_rl)),
            ("SeatRearRight", Some(seat), Container(20, seat_rr)),
            ("GloveBox", Some(glove), Container(5, box_items)),
            ("GasTank", Some(tank), Tank(self.fuel)),
            ("Battery", Some(battery), Battery(uses)),
            ("Engine", None, Bare),
            ("Muffler", Some(muffler), Plain),
            ("EngineDoor", Some(hood), Door(switches.hood, false)),
            ("Heater", None, heater.map_or(Bare, Climate)),
            ("Windshield", Some(front), Glass),
            ("WindshieldRear", Some(rear), Glass),
            ("WindowFrontLeft", Some(front_window), Glass),
            ("WindowFrontRight", Some(front_window), Glass),
            ("WindowRearLeft", Some(rear_window), Glass),
            ("WindowRearRight", Some(rear_window), Glass),
            ("DoorFrontLeft", Some(front_door), Door(fl, false)),
            ("DoorFrontRight", Some(front_door), Door(fr, false)),
            ("DoorRearLeft", Some(rear_door), Door(rl, false)),
            ("DoorRearRight", Some(rear_door), Door(rr, false)),
            ("TireFrontLeft", Some(tire), Tire),
            ("TireFrontRight", Some(tire), Tire),
            ("TireRearLeft", Some(tire), Tire),
            ("TireRearRight", Some(tire), Tire),
            ("BrakeFrontLeft", Some(brake), Brake),
            ("BrakeFrontRight", Some(brake), Brake),
            ("BrakeRearLeft", Some(brake), Brake),
            ("BrakeRearRight", Some(brake), Brake),
            ("SuspensionFrontLeft", Some(strut), Suspension),
            ("SuspensionFrontRight", Some(strut), Suspension),
            ("SuspensionRearLeft", Some(strut), Suspension),
            ("SuspensionRearRight", Some(strut), Suspension),
            ("Radio", None, Bare),
            ("HeadlightLeft", Some(bulb), Lamp([0.5, 2.5, 0.75, 36.0])),
            ("HeadlightRight", Some(bulb), Lamp([-0.5, 2.5, 0.75, 36.0])),
            ("HeadlightRearLeft", Some(bulb), Lamp([0.5, -1.6, 0.2, 3.0])),
            (
                "HeadlightRearRight",
                Some(bulb),
                Lamp([-0.5, -1.6, 0.2, 3.0]),
            ),
            ("PassengerCompartment", None, Bare),
        ];
        out.0.extend(
            i16::try_from(parts.len())
                .map_err(|_| Error::Length)?
                .to_be_bytes(),
        );
        for (index, (name, registry, kind)) in parts.into_iter().enumerate() {
            out.utf(name)?;
            out.0.push(1);
            out.0.extend((-1.0_f32).to_be_bytes());
            out.0.push(u8::from(registry.is_some()));
            if let Some(registry) = registry {
                let offset = i32::try_from(index).map_err(|_| Error::Index)?;
                let id = self.first_item.0.checked_add(offset).ok_or(Error::Index)?;
                kind.item(out, registry, ItemId(id));
            }
            kind.contents(out, name)?;
            kind.controls(out, switches.headlights && uses > 0);
        }
        Ok(())
    }

    /// Appends model properties after the component list in `out`.
    ///
    /// # Errors
    ///
    /// Propagates an invalid string length before the authority record.
    fn properties(self, out: &mut Writer) -> Result<(), Error> {
        // No key in the door or ignition, no broken wiring and no rust.
        out.0.extend([0, u8::from(self.hotwired), 0, 0]);
        out.0.extend(0.0_f32.to_be_bytes());
        out.0
            .extend(self.color.into_iter().flat_map(f32::to_be_bytes));
        out.int(ENGINE_POWER);
        out.0.extend(self.id.0.to_be_bytes());
        out.int(self.mechanical_id);
        out.0.push(0);
        out.0.extend(0.0_f64.to_be_bytes());
        out.utf("")?;
        out.0.extend(0.0_f64.to_be_bytes());
        // No current key, blood or tow attachment. There is no parent.
        out.0.extend([0; 3]);
        out.int(-1);
        out.0.extend(0.0_f32.to_be_bytes());
        out.0
            .extend([u8::from(self.passengers.iter().any(Option::is_some)), 0, 0]);
        out.int(1);
        out.0.push(0);
        Ok(())
    }
}
