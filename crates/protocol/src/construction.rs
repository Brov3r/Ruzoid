//! Primary construction and demolition requests and private action replies.
//!
//! Parsing never grants access to a container or creates a world object.
//! The simulation must validate the actor, recipe, face, costs, selected
//! object and current world state. See [Request::decode] and [phase].

use crate::{
    connected::OnlineId,
    create::Reader,
    equipment::{ActionId, ItemId},
    login::{Error, take},
    objects::{Object, Square, VehicleId},
};

/// A client's action reference and validated request. See [Self::decode].
#[derive(Debug, PartialEq, Eq)]
pub struct Request<'a> {
    /// Opaque nonzero reference scoped to the sending session.
    pub action: ActionId,
    /// One structural proposal borrowing entity names for lifetime `'a`.
    pub kind: Kind<'a>,
}

/// One requested operation, with borrowed names from [Request::decode].
#[derive(Debug, PartialEq, Eq)]
pub enum Kind<'a> {
    /// An ID 123 entity proposal.
    Build(
        /// Checked arguments, borrowing from the packet for lifetime `'a`.
        Build<'a>,
    ),
    /// An ordinary ID 122 demolition action.
    Destroy {
        /// Map object at the time of selection.
        object: Object,
        /// Chosen section, subject to the target's actual wall properties.
        corner: Corner,
    },
    /// The legacy timed action constructor, distinct from the entity menu.
    Barricade {
        /// Target door, window or frame requiring a current side check.
        object: Object,
        /// Requested material, without a claim on any inventory instance.
        material: Material,
    },
    /// Remove one section on the actor's current side.
    Unbarricade {
        /// Target object, distinct from the attached barricade.
        object: Object,
    },
    /// An explicit state-zero request, separate from general ID 121 cancellation.
    Cancel {
        /// True for ID 123 and false for ID 122.
        build: bool,
    },
}

/// Target selection of a sledgehammer action. See [Kind::Destroy].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Corner {
    /// Object without a selected wall direction.
    Whole,
    /// West-facing section.
    West,
    /// North-facing section.
    North,
}

/// Legacy barricade type. See [Kind::Barricade].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Material {
    /// One wooden board.
    Plank,
    /// A metal sheet.
    SheetMetal,
    /// A set of metal bars.
    MetalBar,
}

/// Ordered arguments of an entity construction. See [Kind::Build].
#[derive(Debug, PartialEq, Eq)]
pub struct Build<'a> {
    /// Placement tile, which can differ from the door or pane owner.
    pub square: Square,
    /// Cursor's north flag, separate from the selected recipe face.
    pub north: bool,
    /// Optional cursor sprite name borrowed for lifetime `'a`, possibly empty.
    pub sprite: &'a str,
    /// Matching Name and ObjectInfo strings borrowed for lifetime `'a`.
    pub entity: &'a str,
    /// One-based rotation, west, north, east or south.
    pub face: u8,
    /// Nearby containers supplied by the UI. Each requires independent authority.
    pub containers: Vec<Source>,
}

/// One untrusted container address from [Build::containers].
#[derive(Debug, PartialEq, Eq)]
pub enum Source {
    /// The primary player's own inventory.
    Inventory,
    /// A bag carried by the primary player.
    Bag(
        /// Container item instance to resolve against the active inventory.
        ItemId,
    ),
    /// A stationary object's named inventory slot.
    Station {
        /// Current zero-based map object address.
        object: Object,
        /// Zero-based container index within that object.
        index: i16,
    },
    /// Ground items on one level, sometimes from several adjacent squares.
    Floor {
        /// Main tile of the floor source.
        square: Square,
        /// Explicit X/Y list, empty for an unexpanded source.
        tiles: Vec<[i32; 2]>,
    },
    /// A body on a map tile.
    Body(
        /// Address in the tile's body list.
        Object,
    ),
    /// A loose inventory item on the ground.
    Ground {
        /// Current item location.
        square: Square,
        /// World item instance.
        item: ItemId,
    },
    /// A square object without a separate container index.
    Object(
        /// Map object address.
        Object,
    ),
    /// A vehicle storage part or a bag nested in that part.
    Vehicle {
        /// Claimed vehicle position.
        square: Square,
        /// Vehicle identity in the active world.
        vehicle: VehicleId,
        /// Zero-based part ordinal.
        part: i16,
        /// Nested bag instance, absent for the vehicle part itself.
        bag: Option<ItemId>,
    },
}

/// A private result for a matched request. See [phase].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Reject without claiming changes to the world.
    Reject,
    /// The validated action has started.
    Accept(
        /// Server-selected nonnegative duration in milliseconds.
        i64,
    ),
    /// Durable effects have completed.
    Done,
}

/// Encodes a private reliable ordered channel-one response to `action`.
///
/// Set `build` for ID 123 and clear it for ID 122. The actor is the
/// authenticated online `player`. Only [Phase::Accept] adds a duration.
///
/// # Errors
///
/// Rejects invalid identities, a zero reference or a negative duration.
///
/// # Examples
///
/// ```
/// use protocol::{construction::{phase, Phase}, equipment::ActionId, connected::OnlineId};
/// let bytes = phase(true, ActionId(5), OnlineId(2), Phase::Done)?;
/// assert_eq!(bytes, [0x86, 0, 123, 5, 3, 0, 2]);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn phase(
    build: bool,
    action: ActionId,
    player: OnlineId,
    phase: Phase,
) -> Result<Vec<u8>, Error> {
    if action.0 == 0 || !(0..1024).contains(&player.0) {
        return Err(Error::Field);
    }
    let state = match phase {
        Phase::Reject => 0,
        Phase::Accept(ms) if ms >= 0 => 2,
        Phase::Accept(_) => return Err(Error::Field),
        Phase::Done => 3,
    };
    let mut out = Vec::with_capacity(15);
    out.extend([0x86, 0, if build { 123 } else { 122 }, action.0, state]);
    out.extend(player.0.to_be_bytes());
    if let Phase::Accept(ms) = phase {
        out.extend(ms.to_be_bytes());
    }
    Ok(out)
}

/// Reads a signed short from `r`.
///
/// # Errors
///
/// Rejects truncation.
fn short(r: &mut Reader<'_>) -> Result<i16, Error> {
    Ok(i16::from_be_bytes(take(&mut r.0)?))
}

/// Reads a canonical boolean from `r`.
///
/// # Errors
///
/// Rejects truncation and noncanonical flags.
fn flag(r: &mut Reader<'_>) -> Result<bool, Error> {
    match take(&mut r.0)? {
        [0] => Ok(false),
        [1] => Ok(true),
        _ => Err(Error::Field),
    }
}

/// Reads a zero-based nonnegative index from `r`.
///
/// # Errors
///
/// Rejects negative or missing ordinals.
fn index(r: &mut Reader<'_>) -> Result<i16, Error> {
    let n = short(r)?;
    (n >= 0).then_some(n).ok_or(Error::Index)
}

/// Reads a nonempty instance ID from `r`.
///
/// # Errors
///
/// Rejects a missing item or absent-item sentinel.
fn item(r: &mut Reader<'_>) -> Result<ItemId, Error> {
    let id = r.int()?;
    (id != -1).then_some(ItemId(id)).ok_or(Error::Index)
}

/// Validates the horizontal tile coordinate `n`.
///
/// # Errors
///
/// Rejects values outside the supported map extent.
fn axis(n: i32) -> Result<i32, Error> {
    u16::try_from(n).map(i32::from).map_err(|_| Error::Index)
}

/// Checks a complete tile at `x`, `y` and signed level `z`.
///
/// # Errors
///
/// Rejects unsupported tile coordinates or levels.
fn square(x: i32, y: i32, z: i8) -> Result<Square, Error> {
    if !(-32..=31).contains(&z) {
        return Err(Error::Index);
    }
    Ok(Square {
        x: axis(x)?,
        y: axis(y)?,
        z,
    })
}

/// Reads a map object or container tile from `r`.
///
/// # Errors
///
/// Rejects incomplete and out-of-map positions.
fn position(r: &mut Reader<'_>) -> Result<Square, Error> {
    square(r.int()?, r.int()?, i8::from_be_bytes(take(&mut r.0)?))
}

/// Reads one integral build coordinate from `r`.
///
/// # Errors
///
/// Rejects incomplete, fractional, nonfinite or extreme coordinates.
fn coordinate(r: &mut Reader<'_>) -> Result<i32, Error> {
    let n = f32::from_be_bytes(take(&mut r.0)?);
    if !(-32.0..=65535.0).contains(&n) || n.fract() != 0.0 {
        return Err(Error::Field);
    }
    // The checked interval and integral representation make this conversion exact.
    Ok(n as i32)
}

/// Matches the next UTF `key` and value `tag` in the ordered table `r`.
///
/// # Errors
///
/// Rejects missing or unexpected fields and malformed tags.
fn key(r: &mut Reader<'_>, key: &str, tag: u8) -> Result<(), Error> {
    if take::<1>(&mut r.0)? != [1] || r.text()? != key || take::<1>(&mut r.0)? != [tag] {
        return Err(Error::Field);
    }
    Ok(())
}

/// Verifies the two parts of the character argument in `r` against `player`.
///
/// # Errors
///
/// Rejects a foreign online ID or secondary player.
fn character(r: &mut Reader<'_>, player: OnlineId) -> Result<(), Error> {
    key(r, "character", 8)?;
    if short(r)? != player.0 || take::<1>(&mut r.0)? != [0] {
        return Err(Error::Index);
    }
    Ok(())
}

/// Reads one client ContainerID from `r` without resolving it.
///
/// # Errors
///
/// Rejects secondary players, missing IDs, invalid ordinals and malformed or
/// oversized floor lists. No item or vehicle ownership follows from success.
fn source(r: &mut Reader<'_>) -> Result<Source, Error> {
    let [kind] = take(&mut r.0)?;
    if matches!(kind, 7 | 8) {
        if short(r)? != 0 {
            return Err(Error::Index);
        }
        return Ok(if kind == 7 {
            Source::Inventory
        } else {
            Source::Bag(item(r)?)
        });
    }
    let square = position(r)?;
    Ok(match kind {
        1 => Source::Body(Object {
            square,
            index: index(r)?,
        }),
        2 => Source::Ground {
            square,
            item: item(r)?,
        },
        3 => Source::Object(Object {
            square,
            index: index(r)?,
        }),
        4 => Source::Station {
            object: Object {
                square,
                index: index(r)?,
            },
            index: index(r)?,
        },
        5 | 6 => Source::Vehicle {
            square,
            vehicle: VehicleId(index(r)?),
            part: index(r)?,
            bag: if kind == 5 { Some(item(r)?) } else { None },
        },
        9 => {
            let [count] = take(&mut r.0)?;
            let count = usize::from(count);
            if count == 1 || count > 127 || count > r.0.len() / 8 {
                return Err(Error::Length);
            }
            let mut tiles = Vec::with_capacity(count);
            for _ in 0..count {
                let tile = [axis(r.int()?)?, axis(r.int()?)?];
                if tiles.contains(&tile) {
                    return Err(Error::Field);
                }
                tiles.push(tile);
            }
            Source::Floor { square, tiles }
        }
        _ => return Err(Error::Message),
    })
}

/// Reads nearby container references from `r`, requiring the root inventory.
///
/// # Errors
///
/// Rejects excessive counts, duplicates, unknown address kinds and missing
/// or malformed data before the caller can act on the list.
fn sources(r: &mut Reader<'_>) -> Result<Vec<Source>, Error> {
    key(r, "containers", 26)?;
    let count = usize::try_from(r.int()?).map_err(|_| Error::Length)?;
    if !(1..=64).contains(&count) || count > r.0.len() / 4 {
        return Err(Error::Length);
    }
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        if take::<1>(&mut r.0)? != [9] {
            return Err(Error::Field);
        }
        let next = source(r)?;
        if entries.contains(&next) {
            return Err(Error::Field);
        }
        entries.push(next);
    }
    if !entries.contains(&Source::Inventory) {
        return Err(Error::Index);
    }
    Ok(entries)
}

/// Reads one entity placement from `r` for the expected `player`.
///
/// Names borrow from the original message for lifetime `'a`.
///
/// # Errors
///
/// Rejects invalid syntax, mismatched entity names, unsupported faces or
/// malformed constructor arguments. Recipe checks remain with the owner.
fn build<'a>(r: &mut Reader<'a>, player: OnlineId) -> Result<Build<'a>, Error> {
    let square = square(
        coordinate(r)?,
        coordinate(r)?,
        i8::try_from(coordinate(r)?).map_err(|_| Error::Index)?,
    )?;
    let north = flag(r)?;
    let sprite = r.text()?;
    let symbol = |name: &str| name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    if !symbol(sprite) || r.int()? != 3 {
        return Err(Error::Field);
    }
    key(r, "Type", 1)?;
    if r.text()? != "ISBuildIsoEntity" {
        return Err(Error::Message);
    }
    key(r, "Name", 1)?;
    let entity = r.text()?;
    if entity.is_empty() || !symbol(entity) {
        return Err(Error::Field);
    }
    key(r, "Arguments", 4)?;
    if r.int()? != 4 {
        return Err(Error::Length);
    }
    character(r, player)?;
    key(r, "objectInfo", 18)?;
    if r.text()? != entity {
        return Err(Error::Field);
    }
    key(r, "nSprite", 2)?;
    let face = match f64::from_be_bytes(take(&mut r.0)?) {
        1.0 => 1,
        2.0 => 2,
        3.0 => 3,
        4.0 => 4,
        _ => return Err(Error::Field),
    };
    let containers = sources(r)?;
    Ok(Build {
        square,
        north,
        sprite,
        entity,
        face,
        containers,
    })
}

/// Reads the timed action in `r` for `player`, consuming its constructor once.
///
/// # Errors
///
/// Rejects malformed or unsupported operations, references, flags and names.
fn timed<'a>(r: &mut Reader<'a>, player: OnlineId) -> Result<Kind<'a>, Error> {
    let class = r.text()?;
    if !r.text()?.is_empty() {
        return Err(Error::Field);
    }
    let count = r.int()?;
    character(r, player)?;
    key(r, "item", 7)?;
    if !flag(r)? {
        return Err(Error::Index);
    }
    let index = index(r)?;
    if index > 127 {
        return Err(Error::Index);
    }
    let object = Object {
        square: position(r)?,
        index,
    };
    Ok(match (class, count) {
        ("ISDestroyStuffAction", 3) => {
            key(r, "cornerCounter", 2)?;
            let corner = match f64::from_be_bytes(take(&mut r.0)?) {
                -1.0 => Corner::Whole,
                0.0 => Corner::West,
                1.0 => Corner::North,
                _ => return Err(Error::Field),
            };
            Kind::Destroy { object, corner }
        }
        ("ISBarricadeAction", 4) => {
            key(r, "isMetal", 5)?;
            let sheet = flag(r)?;
            key(r, "isMetalBar", 5)?;
            let material = match (sheet, flag(r)?) {
                (false, false) => Material::Plank,
                (true, false) => Material::SheetMetal,
                (false, true) => Material::MetalBar,
                _ => return Err(Error::Field),
            };
            Kind::Barricade { object, material }
        }
        ("ISUnbarricadeAction", 2) => Kind::Unbarricade { object },
        _ => return Err(Error::Message),
    })
}

/// Validates one complete primary-player action without executing Lua.
impl<'a> Request<'a> {
    /// Decodes `body` from the client using the expected online `player`.
    ///
    /// Only entity builds, the three timed construction classes and explicit
    /// state-zero requests qualify. General cancellation uses ID 121.
    ///
    /// # Errors
    ///
    /// Rejects wrong actors, references, packet IDs, phases, unsupported
    /// tables, invalid coordinates, truncation and trailing data.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{construction::{Kind,Request},connected::OnlineId};
    /// let request = Request::decode(&[0x86,0,123,7,0,0,0], OnlineId(2))?;
    /// assert_eq!(request.kind, Kind::Cancel { build:true });
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn decode(body: &'a [u8], player: OnlineId) -> Result<Self, Error> {
        let [0x86, 0, id @ (122 | 123), reference, state, 0, 0, tail @ ..] = body else {
            return Err(Error::Message);
        };
        if *reference == 0 || !(0..1024).contains(&player.0) {
            return Err(Error::Field);
        }
        let mut r = Reader(tail);
        let kind = match (*id, *state) {
            (_, 0) => Kind::Cancel { build: *id == 123 },
            (122, 1) => timed(&mut r, player)?,
            (123, 1) => Kind::Build(build(&mut r, player)?),
            _ => return Err(Error::Message),
        };
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(Self {
            action: ActionId(*reference),
            kind,
        })
    }
}
