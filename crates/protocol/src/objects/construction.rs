//! Server-owned wooden construction in the Build 42.23.0 map object list.
//!
//! The caller resolves the insertion order and current object address.
//! The typed projection omits Lua state, entity components and metalwork.
//! This layout is source-derived and **UNVERIFIED** on stock traffic.
//!
//! # Examples
//!
//! ```
//! use protocol::objects::{Object, Response, Square, construction::{Barricade, Facing, Wall, WallKind}};
//! let object = Object { square: Square { x: 10, y: 12, z: 0 }, index: 3 };
//! let mut boards = Barricade { object, facing: Facing::West, planks: [1000, 0, 0, 0] };
//! assert_eq!(boards.encode()?.len(), 37);
//! boards.planks[1] = 1100;
//! assert_eq!(boards.update()?.len(), 33);
//! assert_eq!(Response::RemoveItem(object).encode()?.len(), 14);
//! let kind = WallKind::Frame;
//! assert_eq!(kind.max_health(2), Some(90));
//! let sprite = protocol::objects::SpriteId(91237);
//! let mut wall = Wall { object, north: true, kind, sprite, max_health: 90, health: 90 };
//! assert!(wall.encode()?.starts_with(&[0x86, 0, 129, 1, 18]));
//! wall.health = 60;
//! assert_eq!(wall.update()?.len(), 44);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use super::{Error, Object, SpriteId, Writer};

/// Validates the shared full-list locator `object`.
///
/// # Errors
///
/// Rejects missing indices, unsupported coordinates and invalid levels.
fn address(object: Object) -> Result<(), Error> {
    if object.index < 0 {
        return Err(Error::Index);
    }
    object.square.validate()
}

/// Appends the validated `object` locator and list flags to the save in `out`.
fn insert(mut out: Writer, object: Object) -> Vec<u8> {
    out.int(object.square.x);
    out.int(object.square.y);
    out.int(i32::from(object.square.z));
    out.int(i32::from(object.index));
    out.0.extend([1, 0]); // Special object, outside the floor inventory.
    out.0
}

/// Direction from the occupied square toward the opening. See [Barricade].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Facing {
    /// Host square of a north opening.
    North = 0,
    /// Host square of a west opening.
    West = 2,
    /// Square immediately north of the opening.
    South = 4,
    /// Square immediately west of the opening.
    East = 6,
}

/// One to four wooden planks on one side of an opening. See the [example](super::construction).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Barricade {
    /// The separate barricade address, distinct from its window or door.
    pub object: Object,
    /// Direction back to the opening.
    pub facing: Facing,
    /// Health in installation order, followed by zeroes for unused slots.
    pub planks: [i16; 4],
}

/// Writes first placement or a change to an already introduced barricade.
impl Barricade {
    /// Checks the address and the contiguous stack, then writes six health values to `out`.
    ///
    /// # Errors
    ///
    /// Rejects invalid addresses, gaps, no planks or health outside the supported range.
    fn write_health(self, out: &mut Writer) -> Result<(), Error> {
        address(self.object)?;
        let count = self.planks.iter().take_while(|&&hp| hp > 0).count();
        if count == 0
            || self.planks.into_iter().skip(count).any(|hp| hp != 0)
            || self.planks.into_iter().any(|hp| hp > 1500)
        {
            return Err(Error::Field);
        }
        for hp in self.planks {
            out.0.extend(hp.to_be_bytes());
        }
        out.int(0); // Two unused i16 metal slots.
        Ok(())
    }

    /// Returns the complete ID 129 class-27 placement on ordered channel 1.
    ///
    /// Use the same form to introduce the current state to a fresh observer.
    /// See the [example](super::construction).
    ///
    /// # Errors
    ///
    /// Rejects an invalid address or a noncontiguous stack outside 1–1500 HP per plank.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        let mut out = Writer(Vec::with_capacity(37));
        out.0.extend([0x86, 0, 129, 1, 27, self.facing as u8, 4]);
        self.write_health(&mut out)?;
        Ok(insert(out, self.object))
    }

    /// Returns ID 200 STATE for a surviving barricade on ordered channel 0.
    ///
    /// There is no ordering guarantee against ID 129 on channel 1. Use
    /// [super::Response::RemoveItem] when no plank remains. See the [example](super::construction).
    ///
    /// # Errors
    ///
    /// Rejects an invalid address, an empty stack, holes or unsupported health.
    pub fn update(self) -> Result<Vec<u8>, Error> {
        let mut out = Writer(Vec::with_capacity(33));
        out.0.extend([0x86, 0, 200, 0]);
        let square = self.object.square;
        for value in [square.x, square.y] {
            let coordinate = u16::try_from(value).map_err(|_| Error::Field)?;
            out.0.extend(f32::from(coordinate).to_be_bytes());
        }
        out.0.extend(f32::from(square.z).to_be_bytes());
        out.int(i32::from(self.object.index));
        out.0.push(10);
        self.write_health(&mut out)?;
        Ok(out.0)
    }
}

/// Single-edge wooden building profiles. See [Wall].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WallKind {
    /// Climbable frame for a later wall stage.
    Frame,
    /// Basic boarded wall.
    Level1,
    /// Reinforced boarded wall.
    Level2,
    /// Plasterable boarded wall.
    Level3,
    /// Tall log enclosure.
    Log,
}

/// Verified base script data in declaration-independent form.
impl WallKind {
    /// Returns the script name, minimum Woodwork level and base hit points.
    fn profile(self) -> (&'static str, u8, i32) {
        match self {
            Self::Frame => ("WoodenWallFrame", 2, 50),
            Self::Level1 => ("WoodenWallLvl1", 2, 450),
            Self::Level2 => ("WoodenWallLvl2", 4, 550),
            Self::Level3 => ("WoodenWallLvl3", 6, 650),
            Self::Log => ("LogWall", 0, 500),
        }
    }

    /// Returns full HP for a builder's `woodwork` level, or none below the
    /// recipe requirement or above ten. See the [example](super::construction).
    pub fn max_health(self, woodwork: u8) -> Option<i32> {
        let (_, minimum, base) = self.profile();
        let gain = if self == Self::Log { 50 } else { 20 };
        (minimum..=10)
            .contains(&woodwork)
            .then_some(base + gain * i32::from(woodwork))
    }

    /// Returns the authoritative entity key for a tile catalog lookup.
    ///
    /// ```
    /// use protocol::objects::construction::WallKind;
    /// assert_eq!(WallKind::Frame.entity(), "WoodenWallFrame");
    /// ```
    pub fn entity(self) -> &'static str {
        self.profile().0
    }
}

/// One existing single-square wall edge. See the [example](super::construction).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Wall {
    /// Current locator in the complete square list.
    pub object: Object,
    /// North edge when true and west edge otherwise.
    pub north: bool,
    /// Current installed construction stage.
    pub kind: WallKind,
    /// Face resolved by the server from its trusted tile dictionary.
    pub sprite: SpriteId,
    /// Full hit points at construction, independent of subsequent skill gains.
    pub max_health: i32,
    /// Remaining positive hit points.
    pub health: i32,
}

/// Generates class-18 wall state without arbitrary scripts or item tables.
impl Wall {
    /// Verifies the insertion address and the two hit-point values.
    ///
    /// # Errors
    ///
    /// Rejects an invalid address, an impossible original maximum or a destroyed wall.
    fn validate(self) -> Result<(), Error> {
        address(self.object)?;
        if self.sprite.0 < 0
            || !(1..=self.max_health).contains(&self.health)
            || !(0..=10).any(|level| self.kind.max_health(level) == Some(self.max_health))
        {
            return Err(Error::Field);
        }
        Ok(())
    }

    /// Returns a complete special-object insertion (ID 129, ordered channel 1).
    ///
    /// An upgrade requires prior removal of its predecessor. See the [example](super::construction).
    ///
    /// # Errors
    ///
    /// Rejects invalid coordinates, index, script health or text lengths.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let mut out = Writer(Vec::with_capacity(88));
        out.0.extend([0x86, 0, 129, 1, 18]);
        let sprite = self.sprite;
        out.int(sprite.0);
        out.0.extend([0x24, 8]); // Highlight and inline object name.
        out.utf(self.kind.profile().0)?;
        let maximum = self.max_health != 500;
        let damaged = self.health != self.max_health;
        let climb = matches!(self.kind, WallKind::Frame | WallKind::Log);
        let flags = (1_u64 << 38) // Explicit generic thump sound.
            | (u64::from(climb) << 25)
            | (1 << 24) // Thumpable.
            | (u64::from(self.kind == WallKind::Level3) << 18)
            | (1 << 17) // Dismantlable.
            | (1 << 5) // Closed sprite.
            | (u64::from(damaged) << 4)
            | (u64::from(maximum) << 3)
            | (u64::from(self.north) << 2);
        out.0.extend(flags.to_be_bytes());
        if maximum {
            out.int(self.max_health);
        }
        if damaged {
            out.int(self.health);
        }
        out.int(sprite.0);
        out.utf("ZombieThumpGeneric")?;
        Ok(insert(out, self.object))
    }

    /// Returns reliable ID 197 for a surviving, previously introduced wall.
    ///
    /// This packet cannot replace a wall stage or introduce a missing object.
    /// See the [example](super::construction).
    ///
    /// # Errors
    ///
    /// Rejects invalid state and indices outside the nonnegative signed byte range.
    pub fn update(self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let index = i8::try_from(self.object.index).map_err(|_| Error::Index)?;
        let mut out = Writer(Vec::with_capacity(44));
        out.0.extend([0x86, 0, 197]);
        let square = self.object.square;
        out.int(square.x);
        out.int(square.y);
        out.int(i32::from(square.z));
        out.0.extend([index.to_be_bytes()[0], 1, 0, 18]);
        out.int(0); // Zero f32 water reserve.
        out.0.push(0); // No fluid component.
        out.int(self.health);
        out.0.extend([0; 4]); // Neither open nor locked.
        out.int(-1); // No key.
        out.int(self.health);
        out.0.extend((-1_i16).to_be_bytes()); // No door action owner.
        out.0.extend([0, 0]);
        Ok(out.0)
    }
}
