//! Offline Build 42.23.0 stationary container discovery for the unmodified map.
//!
//! The standalone tool produces candidate addresses, policy codes and access masks.
//! See map-discovery.md for inputs, limits, evidence and unresolved behavior.

use std::{
    collections::{HashMap, HashSet},
    env,
    fs::{self, File},
    io::{self, Error, Read, Result, Write},
    path::Path,
};

/// Interoperability tuple in the output's bytewise sort order.
type Record = [u8; 9];

/// Temporary marker on an ordinary storage profile without a loot rule.
///
/// The high bit goes into a separate bitmap before any records are written.
const UNSTOCKED: u8 = 0x80;

/// Splits the sorted storage `records` into addresses and a low-bit-first policy.
///
/// When `expanded` is false, callers requesting only legacy indexes receive
/// the original addresses. A missing bitmap must never imply extra loot.
fn separate_policy(records: &mut Vec<Record>, expanded: bool) -> Vec<u8> {
    if !expanded {
        records.retain(|[_, _, _, _, _, _, _, profile, _]| profile & UNSTOCKED == 0);
        return Vec::new();
    }
    let mut bits = vec![0u8; records.len().div_ceil(8)];
    for (byte, chunk) in bits.iter_mut().zip(records.chunks_mut(8)) {
        for (bit, [_, _, _, _, _, _, _, profile, _]) in chunk.iter_mut().enumerate() {
            if *profile & UNSTOCKED != 0 {
                *byte |= 1 << bit;
                *profile &= !UNSTOCKED;
            }
        }
    }
    bits
}

/// One bit per completed Build 42.23.0 lot pack, with two spare bits per row.
type Coverage = [[u8; 10]; 63];

/// Marks a fully scanned source `origin` in `coverage`.
///
/// # Errors
///
/// Rejects duplicate origins and coordinates beyond the verified map dimensions.
fn mark_complete(coverage: &mut Coverage, [x, y]: [u8; 2]) -> Result<()> {
    if x >= 78 {
        return Err(invalid());
    }
    let byte = coverage
        .get_mut(usize::from(y))
        .and_then(|row| row.get_mut(usize::from(x / 8)))
        .ok_or_else(invalid)?;
    let mask = 1 << (x % 8);
    if *byte & mask != 0 {
        return Err(invalid());
    }
    *byte |= mask;
    Ok(())
}

/// Tile coordinates and a local furniture variant, zero for an empty neighbor.
type Site = [u8; 6];

/// Ground-level window X, Y and a direction with output-specific side flags.
type Pane = [u8; 5];

/// Output file and independent two-bit flags for each ground-level pane address.
type PaneMask<'a> = (&'a Path, HashMap<[u8; 4], u8>);

/// Supplemental flag for a solid object on the pane tile.
const HOST_BLOCKED: u8 = 4;
/// Supplemental flag for a solid object across the pane.
const OPPOSITE_BLOCKED: u8 = 8;
/// Supplemental flag for one separate rug before the frame, moving the pane to slot three.
const RUG: u8 = 16;

/// Creates a data error without embedding any imported text.
fn invalid() -> Error {
    Error::new(
        io::ErrorKind::InvalidData,
        "invalid or unsupported map data",
    )
}

/// Reads one bounded input from `path` without mapping any part of the installation.
///
/// # Errors
///
/// Propagates read failures and rejects files exceeding 16 MiB.
fn read(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let limit = 16 * 1024 * 1024;
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() > usize::try_from(limit).map_err(|_| invalid())? {
        return Err(invalid());
    }
    Ok(bytes)
}

/// Cursor over the unread bytes of one file or chunk.
struct Input<'a>(
    /// Remaining data, borrowed until the file is released.
    &'a [u8],
);

/// Little-endian file decoding, independent of the network byte order.
impl<'a> Input<'a> {
    /// Consumes `count` bytes.
    ///
    /// # Errors
    ///
    /// Rejects a short input before changing the cursor.
    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(count).ok_or_else(invalid)?;
        self.0 = rest;
        Ok(data)
    }

    /// Reads one signed file integer.
    ///
    /// # Errors
    ///
    /// Rejects truncation.
    fn int(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| invalid())?,
        ))
    }

    /// Reads a nonnegative field bounded by `maximum`.
    ///
    /// # Errors
    ///
    /// Rejects truncation and values outside the declared range.
    fn count(&mut self, maximum: usize) -> Result<usize> {
        let count = usize::try_from(self.int()?).map_err(|_| invalid())?;
        if count > maximum {
            return Err(invalid());
        }
        Ok(count)
    }

    /// Reads one newline-delimited field, trimming surrounding whitespace.
    ///
    /// # Errors
    ///
    /// Rejects unterminated strings, invalid UTF-8 and fields above 4096 bytes.
    fn line(&mut self) -> Result<&'a str> {
        let size = self
            .0
            .iter()
            .take(4097)
            .position(|b| *b == b'\n')
            .ok_or_else(invalid)?;
        Ok(std::str::from_utf8(self.take(size + 1)?)
            .map_err(|_| invalid())?
            .trim())
    }

    /// Consumes the version-one signature for file family `magic`.
    ///
    /// # Errors
    ///
    /// Rejects other formats and versions.
    fn header(&mut self, magic: &[u8; 4]) -> Result<()> {
        if self.take(4)? != magic || self.int()? != 1 {
            return Err(invalid());
        }
        Ok(())
    }
}

/// Independent object constructors that take precedence over attachments.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Constructor {
    /// Ovens and microwaves with sprite-derived primary slots.
    Stove,
    /// Ordinary charcoal and propane barbecue compartments.
    Barbecue,
    /// Wood stove with a capacity declared in the sprite.
    WoodStove,
    /// Radio signal with no inventory compartment.
    Radio,
    /// Television signal with no inventory compartment.
    Television,
}

/// Static facts needed to count objects and candidate slots on a square.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Tile {
    /// The sprite has a property outside the single-wall whitelist.
    complex_wall: bool,
    /// Extra collision flags independent of ordering and activation rules.
    collision: map_collision::Properties,
    /// Loader facts independent of placement and gameplay eligibility.
    order: map_order::Facts,
    /// Indoor plant, south-facing fridge or east-facing fridge, respectively.
    appearance: u8,
    /// Unresolved or special object whose insertion is outside this subset.
    skip: bool,
    /// Expected object class of a storage or signal declaration.
    declaration: Option<Constructor>,
    /// Independently declared class in the sprite's IsoType field.
    constructor: Option<Constructor>,
    /// A restriction other than an independently recognized constructor.
    blocked_storage: bool,
    /// True for a solid floor, including the first object on supported tiles.
    floor: bool,
    /// Full diamond footprint required for a furniture placement candidate.
    diamond: bool,
    /// Raised, obstructed or otherwise unsuitable floor.
    obstructed: bool,
    /// Local base variant or the lower variant used by a stack replacement.
    carton: u8,
    /// Expected negative sprite displacement for a supported upper layer.
    replacement: i8,
    /// Verified stack level above a base box, or zero for an ordinary sprite.
    upper: u8,
    /// A movable sprite can qualify for the restricted furniture list.
    movable: bool,
    /// Whether the installed container declaration matches the exact variant.
    compartment: bool,
    /// Grid, custom implementation or tool requirement outside this subset.
    restricted: bool,
    /// Validated face for a small chest requiring an exact orientation.
    faced: bool,
    /// An attached floor decoration consumes no object slot.
    decoration: bool,
    /// One of the four road edge markings inspected for the V pickup sites.
    street_edge: bool,
    /// A wall decoration needs an earlier, matching anchor.
    overlay: bool,
    /// Light switches create a separate object even with a wall overlay flag.
    switch: bool,
    /// West and north attachment requirements in bits zero and one.
    attachment: u8,
    /// West and north wall edges in bits zero and one.
    walls: u8,
    /// Opaque west and north collision edges, independent of overlay anchors.
    opaque: u8,
    /// A frame, opening or climbable obstacle rules out a static wall verdict.
    opening: bool,
    /// Direction of the frame object with west in bit zero and north in bit one.
    frame: u8,
    /// Door wall bearing a west or north opening.
    door_wall: u8,
    /// Optional separate door frame matching the opening.
    door_frame: u8,
    /// Direction of the door leaf itself.
    door: u8,
    /// Explicit ordinary door name, excluding fence gates.
    named_door: bool,
    /// Only a standard door material is supported.
    door_material: bool,
    /// Recognized wood or metal door, excluding sliders.
    door_sound: bool,
    /// Special strength or a forced lock excludes normal door controls.
    special_door: bool,
    /// Explicit forced lock on this single leaf.
    door_forced: bool,
    /// A fence family sets a 100-point health limit.
    door_fence: bool,
    /// A climbable leaf clears its key and latch before interaction.
    door_hoppable: bool,
    /// Multipart frames and moving sections require separate handling.
    multipart: bool,
    /// Double-door role 1–8 or garage role 9–14 on a real leaf only.
    door_panel: u8,
    /// The garage's own side marker, independent of room membership.
    door_interior: bool,
    /// Alternate east and south edges for an opened double-door sprite.
    door_swing: u8,
    /// Checked closed and opened pair for a movable double panel.
    door_motion: bool,
    /// Alternate sprite of a single door on an open placement.
    leaf_open: bool,
    /// Additional wall priority after inserting a door in the object list.
    ordered_wall: bool,
    /// Unbreakable west and north window walls participating in cut order.
    glass_wall: u8,
    /// A southeast pillar acts as a distinct wall attachment target.
    southeast: bool,
    /// This overlay requires a southeast pillar instead of an ordinary wall.
    attached_se: bool,
    /// Transparent solid floors do not replace a prior diamond floor.
    transparent_floor: bool,
    /// Custom inventory item declared on this object.
    custom_item: bool,
    /// Explicit wall type, including bare opening frames without glass.
    wall_type: bool,
    /// Direction of the separate glass pane, distinct from its frame.
    pane: u8,
    /// Signed offset in the sprite sheet for the shattered glass variant.
    window_smashed_offset: i16,
    /// Signed offset in the sprite sheet for the empty glass variant.
    window_removed_offset: i16,
    /// Signed offset in the sprite sheet for the open variant.
    window_open_offset: i16,
    /// Initial damage translated from the reverse sprite maps.
    window_damage: u8,
    /// A stair segment has an explicit landing exception.
    window_stairs: bool,
    /// Potentially protects a window on the same edge from impact.
    window_invincible: bool,
    /// Grime definition for a full-height uninterrupted window.
    full_window: bool,
    /// Commercial glass can be removed after smashing.
    removes: bool,
    /// Static air conditioner mounted on the pane wall.
    conditioner: bool,
    /// Explicit non-floor wall attachment.
    wall_object: bool,
    /// Whether this sprite explicitly declares a closed, intact state.
    closed: bool,
    /// The sprite declares a recognized smashed replacement offset.
    smashable: bool,
    /// Door-independent opening offset of an operable window sprite.
    opens: bool,
    /// Permanently locked by the map definition.
    permanent: bool,
    /// West or north edge of a possible host-side curtain.
    drape: u8,
    /// The object declares window attachment behavior.
    window_object: bool,
    /// An obstruction, water or protected edge excludes glass placement.
    blocks_glass: bool,
    /// Furniture type and collision must both be present on a supported bed.
    bed: bool,
    /// A solid transparent object prohibits broken glass on the square.
    solid_trans: bool,
    /// Opaque solid furniture has the same glass exclusion as solid transparent furniture.
    solid: bool,
    /// Stair exceptions and special surfaces cannot prove a blocked landing.
    special_surface: bool,
    /// Placement blocker used to recognize an ordinary solid furnishing.
    blocks_placement: bool,
    /// A floor rug is a separate object unless declared as an overlay.
    rug: bool,
    /// Explicit ground attachment of the rug before a frame.
    attached_floor: bool,
    /// Optional curtain after a bed, with no additional objects.
    curtain: bool,
    /// Existing countertop anchors suppress subsequent countertop objects.
    anchor: bool,
    /// Countertop decoration or standalone object depending on earlier anchors.
    countertop: bool,
    /// Local primary profile, with zero meaning no established loot profile.
    profile: u8,
    /// Ordinary primary slot with no verified item generation rule.
    unstocked: bool,
    /// Dedicated fireplace family, constructed before generic wall overlays.
    storage_fire: bool,
    /// A plain ordinal in the original loot pass before damage resolution.
    storage_prior: bool,
    /// A passive feeder declaration without general inventory rights.
    storage_trough: Option<map_storage::Owner>,
    /// A declaration whose script or item checks require separate authorization.
    storage_restricted: bool,
    /// Capacity override in local units, zero for the policy default.
    capacity: u8,
    /// Whether a freezer compartment exists.
    freezer: bool,
    /// Freezer capacity override in local units.
    cold_capacity: u8,
}

/// Classification from the installed sprite properties.
impl Tile {
    /// Incorporates one `key` and `value`, including late property patches.
    ///
    /// # Errors
    ///
    /// Rejects nonnumeric capacity declarations.
    fn property(&mut self, key: &str, value: &str) -> Result<()> {
        self.complex_wall |= match key {
            "wall" | "WallW" | "WallN" | "BurntTile" | "IsPaintable" => false,
            "PaintingType" | "WallType" => value != "wall",
            "MaterialType" => value == "Glass",
            _ => true,
        };
        self.collision.observe(key);
        self.order.observe(key, value);
        let capacity = || value.parse::<u8>().map(|n| n.max(1)).map_err(|_| invalid());
        match key {
            "DoorWallW" => self.door_wall |= 1,
            "DoorWallN" => self.door_wall |= 2,
            "doorFrW" => self.door_frame |= 1,
            "doorFrN" => self.door_frame |= 2,
            "doorW" => self.door |= 1,
            "doorN" => self.door |= 2,
            "open" => self.leaf_open = true,
            "TreatAsWallOrder" => self.ordered_wall = true,
            "UnbreakableWindowW" => self.glass_wall |= 1,
            "UnbreakableWindowN" => self.glass_wall |= 2,
            "UnbreakableWindowNW" => self.glass_wall |= 3,
            "WallSE" => self.southeast = true,
            "attachedSE" => self.attached_se = true,
            "transparentFloor" => self.transparent_floor = true,
            "CustomItem" => self.custom_item = true,
            "wall" => self.wall_type = true,
            "CustomName" => self.named_door = value == "Door",
            "forceLocked" => {
                self.special_door = true;
                self.door_forced = true;
            }
            "HoppableW" | "HoppableN" => {
                self.special_door = true;
                self.door_hoppable = true;
            }
            "Material" => self.door_material = value == "Door",
            "DoorSound" => {
                self.door_sound = matches!(value, "WoodDoor" | "MetalDoor" | "WoodShackDoor")
            }
            "DoubleDoor1" | "DoubleDoor2" => self.multipart = true,
            "DoubleDoor" | "GarageDoor" if value.is_empty() => self.multipart = true,
            "DoubleDoor" | "GarageDoor" => {
                let part = value.parse::<u8>().map_err(|_| invalid())?;
                let code = match (key, part) {
                    ("DoubleDoor", 1..=8) => part,
                    ("GarageDoor", 1..=6) => part + 8,
                    _ => return Err(invalid()),
                };
                if self.door_panel != 0 && self.door_panel != code {
                    return Err(invalid());
                }
                self.door_panel = code;
                self.multipart = true;
                self.leaf_open = matches!(code, 5..=8 | 12..=14);
            }
            "InteriorSide" => self.door_interior = true,
            "attachedE" => self.door_swing |= 1,
            "attachedS" => self.door_swing |= 2,
            _ => {}
        }
        match key {
            "GrimeType" if value == "FullWindow" => self.full_window = true,
            "SmashedTileOffset" => {
                self.window_smashed_offset = value.parse().map_err(|_| invalid())?
            }
            "OpenTileOffset" => self.window_open_offset = value.parse().map_err(|_| invalid())?,
            "GlassRemovedOffset" if value == "12" => self.removes = true,
            "CustomName" if value == "Conditioner" => self.conditioner = true,
            "MoveType" if value == "WallObject" => self.wall_object = true,
            "bed" => self.bed = true,
            "solidtrans" => self.solid_trans = true,
            "solid" => self.solid = true,
            "BlocksPlacement" => self.blocks_placement = true,
            "MoveType" if value == "FloorRug" => self.rug = true,
            "attachedFloor" => self.attached_floor = true,
            "stairsBN"
            | "stairsBW"
            | "stairsMN"
            | "stairsMW"
            | "stairsTN"
            | "stairsTW"
            | "water"
            | "FloorHeight"
            | "transparentFloor"
            | "makeWindowInvincible" => {
                self.special_surface = true;
            }
            "curtainE" | "curtainS" => self.curtain = true,
            _ => {}
        }
        match key {
            "WindowW" => self.frame |= 1,
            "WindowN" => self.frame |= 2,
            "GlassRemovedOffset" => {
                self.window_removed_offset = value.parse().map_err(|_| invalid())?
            }
            "windowW" => self.pane |= 1,
            "windowN" => self.pane |= 2,
            "IsClosedState" => self.closed = true,
            "SmashedTileOffset" if matches!(value, "4" | "56") => self.smashable = true,
            "OpenTileOffset" if matches!(value, "2" | "32") => self.opens = true,
            "WindowLocked" => self.permanent = true,
            "curtainW" => self.drape |= 1,
            "curtainN" => self.drape |= 2,
            "MoveType" if value == "WindowObject" => self.window_object = true,
            "solid"
            | "solidtrans"
            | "tree"
            | "water"
            | "FloorHeight"
            | "transparentFloor"
            | "makeWindowInvincible" => self.blocks_glass = true,
            _ => {}
        }
        match key {
            "WallW" => self.opaque |= 1,
            "stairsBN" | "stairsBW" | "stairsMN" | "stairsMW" | "stairsTN" | "stairsTW" => {
                self.window_stairs = true
            }
            "makeWindowInvincible" => self.window_invincible = true,
            "WallN" => self.opaque |= 2,
            "WallNW" => self.opaque |= 3,
            "DoorWallW"
            | "DoorWallN"
            | "DoorWallWTrans"
            | "DoorWallNTrans"
            | "HoppableW"
            | "HoppableN"
            | "TallHoppableW"
            | "TallHoppableN"
            | "UnbreakableWindowW"
            | "UnbreakableWindowN"
            | "UnbreakableWindowNW"
            | "GlassRemovedOffset"
            | "TieSheetRope"
            | "doorTrans" => self.opening = true,
            _ => {}
        }
        match key {
            "solidfloor" => self.floor = true,
            "diamondFloor" => self.diamond = true,
            "FloorHeight" | "RoofGroup" | "WestRoofT" | "transparentFloor" | "BlocksPlacement"
            | "water" | "solid" | "solidtrans" | "natureFloor" | "grassFloor" => {
                self.obstructed = true
            }
            "IsMoveAble" => self.movable = true,
            "Facing"
                if matches!(
                    (self.carton, value),
                    (12, "S") | (13, "E") | (14, "N") | (15, "W")
                ) =>
            {
                self.faced = true
            }
            "SpriteGridPos" | "PickUpTool" | "PlaceTool" | "PickUpLevel" | "MoveType"
            | "Facing" => self.restricted = true,
            "FloorOverlay" => self.decoration = true,
            "WallOverlay" => self.overlay = true,
            "lightswitch" => self.switch = true,
            "attachedW" => self.attachment |= 1,
            "attachedN" => self.attachment |= 2,
            "WallW" | "WallWTrans" | "DoorWallW" | "DoorWallWTrans" | "cutW" => self.walls |= 1,
            "WallN" | "WallNTrans" | "DoorWallN" | "DoorWallNTrans" | "cutN" => self.walls |= 2,
            "WallNW" | "WallNWTrans" => self.walls |= 3,
            "Countertop" => self.countertop = true,
            "CountertopAttach" => self.anchor = true,
            "ContainerCapacity" => self.capacity = capacity()?,
            "Freezer" => self.freezer = true,
            "FreezerCapacity" => self.cold_capacity = capacity()?,
            "container" => {
                self.storage_fire = matches!(value, "fireplace" | "campfire" | "brazier");
                self.storage_trough = (value == "trough").then_some(map_storage::Owner::Untyped);
                self.declaration = match value {
                    "stove" | "microwave" => Some(Constructor::Stove),
                    "barbecue" | "barbecuepropane" => Some(Constructor::Barbecue),
                    "woodstove" => Some(Constructor::WoodStove),
                    _ => None,
                };
                self.compartment = matches!(
                    (self.carton, value),
                    (1..=4, "cardboardbox")
                        | (5, "smallcrate")
                        | (6..=7, "crate")
                        | (8..=11, "militarycrate")
                        | (12..=15, "locker")
                );
                self.profile = match value {
                    "wardrobe" => 1,
                    "dresser" | "sidetable" => 2,
                    "locker" => 3,
                    "clothingrack" => 5,
                    "crate" | "smallcrate" | "metal_shelves" | "shelves" | "toolcabinet"
                    | "cardboardbox" | "smallbox" | "militarylocker" | "militarycrate" => 6,
                    "desk" | "filingcabinet" => 7,
                    "clothingwasher" | "clothingdryer" | "clothingdryerbasic" => 8,
                    "counter" | "overhead" | "dishescabinet" => 9,
                    "fridge" => 10,
                    "medicine" => 11,
                    _ => 0,
                };
                // Plants do not create an ItemContainer. Heating and feeding
                // objects have separate construction or ownership rules.
                self.unstocked = self.profile == 0
                    && !matches!(
                        value,
                        "" | "fruitbusha"
                            | "fruitbushb"
                            | "fruitbushc"
                            | "fruitbushd"
                            | "fruitbushe"
                            | "corn"
                            | "campfire"
                            | "fireplace"
                            | "trough"
                    );
            }
            "CustomName" if value == "Mannequin" => self.exclude(),
            "CustomName" if value == "Toaster" => {
                self.blocked_storage = true;
                self.storage_restricted = true;
            }
            "GroupName" if matches!(value, "Coffee" | "Espresso") => {
                self.blocked_storage = true;
                self.storage_restricted = true;
            }
            "CustomItem" => self.skip = true,
            "signal" => {
                self.skip = true;
                self.declaration = match value {
                    "radio" => Some(Constructor::Radio),
                    "tv" => Some(Constructor::Television),
                    _ => None,
                };
            }
            "IsoType"
                if !matches!(
                    value,
                    "IsoClothingWasher" | "IsoClothingDryer" | "IsoCombinationWasherDryer"
                ) =>
            {
                self.skip = true;
                self.constructor = match value {
                    "IsoStove" => Some(Constructor::Stove),
                    "IsoBarbecue" => Some(Constructor::Barbecue),
                    "IsoFireplace" => Some(Constructor::WoodStove),
                    "IsoRadio" => Some(Constructor::Radio),
                    "IsoTelevision" => Some(Constructor::Television),
                    _ => {
                        self.blocked_storage = true;
                        None
                    }
                };
            }
            "StackReplaceTileOffset" => {
                if self.replacement == 0 || value.parse::<i8>().ok() != Some(self.replacement) {
                    self.exclude();
                } else {
                    self.upper = match (self.carton, self.replacement) {
                        (6..=7, -2) | (8..=11, -4) => 2,
                        _ => 1,
                    };
                }
            }
            "tree" | "WallSE" | "attachedSE" | "doorN" | "doorW" | "windowN" | "windowW"
            | "WindowN" | "WindowW" | "DoubleDoor" | "GarageDoor" => self.exclude(),
            "EntityScript" | "EntityScriptName" => {
                self.storage_restricted = true;
                self.exclude();
            }
            _ => {}
        }
        Ok(())
    }

    /// Rejects an ambiguous layer even on otherwise supported appliances.
    fn exclude(&mut self) {
        self.skip = true;
        self.blocked_storage = true;
    }

    /// Checks a special layer for the extended storage pass alone.
    ///
    /// Both class declarations must agree except for radio sprites that
    /// specify only the signal. A receiver counts but has no item slot.
    fn independent(&self) -> bool {
        if self.blocked_storage
            || self.floor
            || self.freezer
            || self.profile != 0
            || self.decoration
            || self.overlay
            || self.countertop
            || self.replacement != 0
        {
            return false;
        }
        match self.declaration {
            Some(Constructor::Radio | Constructor::Television) => {
                !self.unstocked
                    && (self.declaration == self.constructor
                        || (self.declaration == Some(Constructor::Radio)
                            && self.constructor.is_none()))
            }
            Some(_) => {
                self.declaration == self.constructor
                    && self.unstocked
                    && !self.custom_item
                    && self.capacity != 0
            }
            None => false,
        }
    }

    /// Checks the conservative full-height floor subset for both endpoints.
    fn plain(self) -> bool {
        self.floor
            && self.diamond
            && !self.obstructed
            && !self.skip
            && !self.decoration
            && !self.overlay
            && !self.freezer
            && self.profile == 0
            && self.walls == 0
    }

    /// Matches an attached road edge with no other recognized object properties.
    fn marking(self) -> bool {
        self == Self {
            street_edge: true,
            decoration: true,
            attached_floor: self.attached_floor,
            ..Self::default()
        }
    }

    /// Checks the unclamped Build 42 capacity for a known container.
    fn box_capacity(self) -> bool {
        self.compartment
            && matches!(
                (self.carton, self.capacity),
                (1..=5, 25) | (6, 60) | (7, 40) | (8..=11, 50) | (12..=15, 10)
            )
    }

    /// Returns a supported unstacked container before world changes.
    fn variant(self) -> Option<u8> {
        (self.replacement == 0
            && self.faced == (12..=15).contains(&self.carton)
            && self.movable
            && !self.restricted
            && self.box_capacity()
            && !self.floor
            && !self.freezer
            && !self.skip
            && !self.overlay
            && !self.decoration)
            .then_some(self.carton)
    }
}

/// Loads the base sprite names and applies the installed patches in game order.
///
/// # Errors
///
/// Rejects malformed or out-of-range definitions in `media`.
fn definitions(media: &Path) -> Result<HashMap<String, Tile>> {
    let mut tiles = HashMap::new();
    let mut group = 0u32;
    for file in [
        "newtiledefinitions",
        "tiledefinitions_erosion",
        "tiledefinitions_overlays",
        "tiledefinitions_b42chunkcaching",
        "tiledefinitions_noiseworks.patch",
        "jumbo_trees_big",
        "jumbo_trees",
    ] {
        let bytes = read(&media.join("tile_definitions").join(format!("{file}.tiles")))?;
        let mut r = Input(&bytes);
        r.header(b"tdef")?;
        for _ in 0..r.count(1024)? {
            let sheet = r.line()?;
            r.line()?;
            r.take(8)?;
            let sheet_id = r.int()?;
            let mut grids = map_storage::Grids::default();
            for i in 0..r.count(1024)? {
                let name = format!("{sheet}_{i}");
                let mut tile = Tile::default();
                let target = if file.ends_with(".patch") {
                    tiles.get_mut(&name).unwrap_or(&mut tile)
                } else {
                    if tiles.len() >= 128 * 1024 || name.len() > 256 {
                        return Err(invalid());
                    }
                    // A second definition replaces the earlier sprite. Only
                    // patch files keep the previous definition's properties.
                    tile.order.sheet(sheet);
                    tile.door_fence = name.contains("fences");
                    tile.special_door = tile.door_fence;
                    tile.street_edge = file == "newtiledefinitions"
                        && sheet == "blends_street_01"
                        && (8..=11).contains(&i);
                    if file == "newtiledefinitions" {
                        tile.appearance = match (sheet_id, sheet, i) {
                            (69, "vegetation_indoor_01", 7) => 1,
                            (3, "appliances_refrigeration_01", 22 | 40) => 2,
                            (3, "appliances_refrigeration_01", 23 | 41) => 3,
                            _ => 0,
                        };
                        (tile.carton, tile.replacement) = match (sheet_id, sheet, i) {
                            (94, "furniture_storage_02", 16..=19) => {
                                (u8::try_from(i - 15).map_err(|_| invalid())?, 0)
                            }
                            (94, "furniture_storage_02", 24..=27) => {
                                (u8::try_from(i - 23).map_err(|_| invalid())?, -8)
                            }
                            (94, "furniture_storage_02", 28..=31) => {
                                (u8::try_from(i - 16).map_err(|_| invalid())?, 0)
                            }
                            (54, "location_shop_greenes_01", 35) => (5, 0),
                            (6, "carpentry_01", 16..=21) => (
                                if i < 19 { 6 } else { 7 },
                                -i8::try_from((i - 16) % 3).map_err(|_| invalid())?,
                            ),
                            (190, "location_military_generic_01", 0..=5 | 8..=13) => (
                                8 + u8::try_from(i / 8 * 2 + i % 2).map_err(|_| invalid())?,
                                -i8::try_from(i % 8 / 2 * 2).map_err(|_| invalid())?,
                            ),
                            _ => (0, 0),
                        };
                    }
                    tiles.entry(name).insert_entry(tile).into_mut()
                };
                let mut properties = map_storage::Properties::default();
                for _ in 0..r.count(1024)? {
                    let (key, value) = (r.line()?, r.line()?);
                    target.property(key, value)?;
                    properties.observe(key, value);
                }
                grids.insert(properties, i, target)?;
            }
            grids.resolve(sheet, &mut group, &mut tiles)?;
        }
        if !r.0.is_empty() {
            return Err(invalid());
        }
    }
    map_doors::pairs(&mut tiles)?;
    tiles.insert(
        "jumbo_tree_01_0".to_owned(),
        Tile {
            skip: true,
            blocks_glass: true,
            order: map_order::Facts::jumbo(),
            ..Tile::default()
        },
    );
    window_floors::prepare(&mut tiles)?;
    Ok(tiles)
}

/// Local loot policy hint for a room, zero for no specific preference.
fn room_profile(name: &str) -> u8 {
    if name.contains("gym") || name.contains("locker") || name.contains("fitness") {
        4
    } else if name.contains("school") || name.contains("elementary") || name.contains("classroom") {
        3
    } else if name.contains("clothes") || name.contains("clothing") || name.contains("tailor") {
        5
    } else if name.contains("office") {
        7
    } else if name.contains("laundry") || name.contains("laundromat") {
        8
    } else if name.contains("kitchen") {
        9
    } else if name.contains("bathroom") || name.contains("washroom") {
        11
    } else {
        0
    }
}

/// Cell-local information retained while walking one pack.
struct Cell {
    /// Cell coordinates in 256-tile units.
    origin: [u8; 2],
    /// Lowest elevation in the pack.
    min: i32,
    /// Total number of squares in each chunk, including upper levels.
    count: usize,
    /// Sprite facts indexed by header-local tile ordinal.
    tiles: Vec<Tile>,
    /// Room hints by local (x, y, z), including rooms without storage profiles.
    rooms: HashMap<[u8; 3], u8>,
}

/// Parsing of the supported cell header and placement records.
impl Cell {
    /// Binds the tile dictionary `tiles` to one `header` at `origin`.
    ///
    /// # Errors
    ///
    /// Rejects malformed, truncated or oversized metadata and invalid extents.
    fn parse(header: &[u8], origin: [u8; 2], tiles: &HashMap<String, Tile>) -> Result<Self> {
        let mut r = Input(header);
        r.header(b"LOTH")?;
        let mut local = Vec::new();
        for _ in 0..r.count(65536)? {
            local.push(tiles.get(r.line()?).copied().unwrap_or(Tile {
                skip: true,
                collision: map_collision::Properties::missing(),
                order: map_order::Facts::missing(),
                ..Tile::default()
            }));
        }
        if r.int()? != 8 || r.int()? != 8 {
            return Err(invalid());
        }
        let min = r.int()?;
        let max = r.int()?;
        if min < -32 || max > 31 || min > max {
            return Err(invalid());
        }
        let count = usize::try_from(max - min + 1).map_err(|_| invalid())? * 64;
        let mut rooms = HashMap::new();
        let mut budget = 1_048_576usize;
        for _ in 0..r.count(65536)? {
            let profile = room_profile(r.line()?);
            let z = i8::try_from(r.int()?).map_err(|_| invalid())?.to_be_bytes()[0];
            for _ in 0..r.count(65536)? {
                let x = r.int()?;
                let y = r.int()?;
                let end_x = x.checked_add(r.int()?).ok_or_else(invalid)?;
                let end_y = y.checked_add(r.int()?).ok_or_else(invalid)?;
                for dx in x.max(0)..end_x.min(256) {
                    for dy in y.max(0)..end_y.min(256) {
                        budget = budget.checked_sub(1).ok_or_else(invalid)?;
                        let key = [
                            u8::try_from(dx).map_err(|_| invalid())?,
                            u8::try_from(dy).map_err(|_| invalid())?,
                            z,
                        ];
                        // Keep the first nonzero storage profile on overlaps.
                        let hint = rooms.entry(key).or_insert(profile);
                        if *hint == 0 {
                            *hint = profile;
                        }
                    }
                }
            }
            let objects = r.count(65536)?;
            r.take(objects * 12)?;
        }
        Ok(Self {
            origin,
            min,
            count,
            tiles: local,
            rooms,
        })
    }

    /// Resolves `layers` at the local `position` and appends complete slots to `out`.
    ///
    /// Only known layers in deterministic order qualify. A later ambiguous
    /// layer discards every earlier candidate on the same square.
    ///
    /// # Errors
    ///
    /// Rejects invalid tile references and excessive output.
    fn square(&self, layers: &[u8], position: [u8; 3], out: &mut Vec<Record>) -> Result<()> {
        self.storage_rows(layers, position, out, false)
    }

    /// Appends storage rows from `layers` at `position` to `out`.
    ///
    /// With `devices`, accept additional independent appliances or receivers
    /// in otherwise unambiguous stacks. Those squares were previously rejected
    /// as a whole. They carry no inferred loot, even on adjacent counters.
    ///
    /// # Errors
    ///
    /// Rejects invalid tile references and excessive output.
    fn storage_rows(
        &self,
        layers: &[u8],
        position: [u8; 3],
        out: &mut Vec<Record>,
        devices: bool,
    ) -> Result<()> {
        let start = out.len();
        let mut extended = false;
        let mut object = 0u8;
        let mut walls = 0;
        let mut anchor = false;
        let mut stack = None;
        for raw in layers.as_chunks::<4>().0 {
            let idx = u32::from_le_bytes(*raw);
            let tile = self
                .tiles
                .get(usize::try_from(idx).map_err(|_| invalid())?)
                .ok_or_else(invalid)?;
            // This pass supplies historical policy and visuals only. The
            // effective damaged sprite still owns its real object ordinal.
            if tile.storage_prior && object != 0 {
                object = object.checked_add(1).ok_or_else(invalid)?;
                stack = None;
                continue;
            }
            let overlay = tile.overlay && !tile.switch;
            // FixStackableObjects replaces the sprite in place. Require
            // a consecutive matching base and the exact level displacement.
            if tile.replacement != 0 {
                let expected = match tile.carton {
                    1..=4 => 1,
                    n => n,
                };
                if tile.upper == 0 || !tile.box_capacity() || stack != Some((expected, tile.upper))
                {
                    out.truncate(start);
                    break;
                }
                stack = Some((expected, tile.upper + 1));
            } else {
                stack = tile.variant().map(|n| (if n <= 4 { 1 } else { n }, 1));
            }
            let extra = devices && tile.skip && tile.independent();
            extended |= extra;
            if (tile.skip && !extra)
                || tile.floor != (object == 0)
                || (overlay
                    && (walls == 0
                        || (tile.attachment != 0 && tile.attachment & walls != tile.attachment)))
            {
                out.truncate(start);
                break;
            }
            if tile.decoration || overlay || (tile.countertop && anchor) {
                continue;
            }
            walls |= tile.walls;
            anchor |= tile.anchor;
            let ordinary = tile.unstocked && !tile.floor;
            if tile.profile != 0 || tile.freezer || ordinary {
                let [cx, cy] = self.origin;
                let [x, y, z] = position;
                let room = self.rooms.get(&position).copied().unwrap_or_default();
                let profile = match (tile.profile, room) {
                    // Room hints may refine existing profiles but must never
                    // turn an unknown container into a source of supplies.
                    (0, _) if ordinary => UNSTOCKED | 6,
                    (3, 4) => 4,
                    (3, 3) => 3,
                    (3, _) => 6,
                    (6 | 9, 3 | 4 | 5 | 7 | 8 | 9 | 11) => room,
                    _ => tile.profile,
                };
                let primary = (profile != 0).then_some((0, profile, tile.capacity));
                let freezer =
                    tile.freezer
                        .then_some((u8::from(profile != 0), 10, tile.cold_capacity));
                for (slot, kind, capacity) in primary.into_iter().chain(freezer) {
                    if out.len() >= 8_000_000 {
                        return Err(invalid());
                    }
                    out.push([
                        cx,
                        x,
                        cy,
                        y,
                        z,
                        object,
                        slot,
                        kind,
                        if capacity == 0 { 16 } else { capacity.min(32) },
                    ]);
                }
            }
            object = object.checked_add(1).ok_or_else(invalid)?;
        }
        if extended {
            let added = out.get_mut(start..).ok_or_else(invalid)?;
            // Secondary compartments and standalone freezers retain only
            // their original eligibility and never become generic storage.
            if added
                .iter()
                .any(|[_, _, _, _, _, _, slot, kind, _]| *slot != 0 || *kind == 10)
            {
                out.truncate(start);
            } else {
                for [_, _, _, _, _, _, _, profile, _] in added {
                    *profile = UNSTOCKED | 6;
                }
            }
        }
        Ok(())
    }

    /// Finds a ground plant or a previously indexed primary fridge slot.
    ///
    /// Requires the last of `layers` to occupy its exact uncompressed
    /// ordinal. `slots` must only contain records from this square.
    fn appearance(&self, x: u8, y: u8, layers: &[u8], slots: &[Record]) -> Option<[u8; 6]> {
        let (words, []) = layers.as_chunks::<4>() else {
            return None;
        };
        let get = |word: &[u8; 4]| {
            self.tiles
                .get(usize::try_from(u32::from_le_bytes(*word)).ok()?)
        };
        let [first, .., last] = words else {
            return None;
        };
        let object = get(last)?;
        let index = u8::try_from(words.len().checked_sub(1)?).ok()?;
        if object.skip || object.decoration || object.overlay || object.floor {
            return None;
        }
        let [cx, cy] = self.origin;
        match object.appearance {
            1 if index == 1
                && get(first)?.plain()
                && object.movable
                && !object.blocks_glass
                && object.profile == 0 => {}
            2 | 3
                if object.profile == 10
                    && object.freezer
                    && slots
                        .iter()
                        .any(|r| matches!(*r,[_,_,_,_,0,id,0,10,_] if id == index)) => {}
            _ => return None,
        }
        Some([cx, x, cy, y, index, object.appearance])
    }

    /// Returns definite opaque edges for a square's `layers` or zero if ambiguous.
    ///
    /// The earlier address pass skips suffixes on unsupported squares, so
    /// validate every ordinal independently before inferring an obstacle.
    ///
    /// # Errors
    ///
    /// Rejects missing local tile definitions and partial ordinals.
    fn edges(&self, layers: &[u8]) -> Result<u8> {
        let (words, []) = layers.as_chunks::<4>() else {
            return Err(invalid());
        };
        let mut edges = 0;
        let mut ambiguous = false;
        for (i, raw) in words.iter().enumerate() {
            let idx = usize::try_from(u32::from_le_bytes(*raw)).map_err(|_| invalid())?;
            let tile = self.tiles.get(idx).ok_or_else(invalid)?;
            // A plain trim reclassified as a damage variant does not
            // remove an independent solid wall from the reach mask.
            if tile.storage_prior && i != 0 {
                continue;
            }
            ambiguous |= tile.floor != (i == 0)
                || tile.skip
                || tile.opening
                || (tile.opaque != 0 && (tile.movable || tile.overlay));
            edges |= tile.opaque;
        }
        Ok(if ambiguous { 0 } else { edges })
    }

    /// Returns a supported container or bare floor at local `position` from exact `layers`.
    ///
    /// Up to two street edges can attach to the floor without consuming an
    /// object index. Any other additional layer disqualifies the tile.
    fn site(&self, layers: &[u8], position: [u8; 3]) -> Option<Site> {
        let tile = |raw: &[u8; 4]| {
            self.tiles
                .get(usize::try_from(u32::from_le_bytes(*raw)).ok()?)
        };
        let ([floor, rest @ ..], []) = layers.as_chunks::<4>() else {
            return None;
        };
        if !tile(floor)?.plain() {
            return None;
        }
        let objects = match rest {
            [a, b, tail @ ..] if tile(a)?.marking() && tile(b)?.marking() => tail,
            [a, tail @ ..] if tile(a)?.marking() => tail,
            _ => rest,
        };
        let kind = match objects {
            [] => 0,
            [object] => tile(object)?.variant()?,
            _ => return None,
        };
        let [cx, cy] = self.origin;
        let [x, y, z] = position;
        Some([cx, x, cy, y, z, kind])
    }

    /// Reads all 1024 chunk streams in `pack`, calling `visit` for each populated square.
    ///
    /// # Errors
    ///
    /// Rejects bad offsets, invalid runs, truncated records and excess data.
    /// Propagates any error processing a square.
    fn scan(&self, pack: &[u8], mut visit: impl FnMut(&[u8], [u8; 3]) -> Result<()>) -> Result<()> {
        let mut input = Input(pack);
        input.header(b"LOTP")?;
        if input.int()? != 1024 {
            return Err(invalid());
        }
        let mut offset = 12 + 1024 * 8;
        for chunk in 0u16..1024 {
            if input.count(pack.len())? != offset || input.int()? != 0 {
                return Err(invalid());
            }
            let mut r = Input(pack.get(offset..).ok_or_else(invalid)?);
            let mut pos = 0;
            while pos < self.count {
                match r.int()? {
                    -1 => {
                        let skip = r.count(self.count - pos)?;
                        if skip == 0 {
                            return Err(invalid());
                        }
                        pos += skip;
                    }
                    count @ 2..=256 => {
                        let n = usize::try_from(count - 1).map_err(|_| invalid())?;
                        r.int()?;
                        let bytes = r.take(n * 4)?;
                        let x = u8::try_from((chunk / 32) * 8).map_err(|_| invalid())?
                            + u8::try_from(pos / 8 % 8).map_err(|_| invalid())?;
                        let y = u8::try_from((chunk % 32) * 8).map_err(|_| invalid())?
                            + u8::try_from(pos % 8).map_err(|_| invalid())?;
                        let z = i8::try_from(
                            self.min + i32::try_from(pos / 64).map_err(|_| invalid())?,
                        )
                        .map_err(|_| invalid())?;
                        visit(bytes, [x, y, z.to_be_bytes()[0]])?;
                        pos += 1;
                    }
                    _ => return Err(invalid()),
                }
            }
            offset = pack.len() - r.0.len();
        }
        if offset != pack.len() {
            return Err(invalid());
        }
        Ok(())
    }
}

/// Landing classification for one same-cell ground tile.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    /// The square or its object properties cannot be resolved.
    Unknown,
    /// Clear ground matching the original glass index.
    Clear,
    /// Legacy solid bed and optional curtain.
    Bed,
    /// Additional verified ground with a non-diamond floor overlay.
    Overlay,
    /// Confirmed solid furnishing without a stairs exception.
    Blocked,
}

/// Recognizes a ground-level ordinary door at local `x` and `y` in `cell`.
///
/// The `layers` must yield a single door after one wall and an optional frame.
/// Returns a packed tile address with the frame bit in the high bit of X,
/// then the west or north edge, or zero when controls cannot be verified.
/// Ambiguous, unsupported or out-of-range stacks yield no address.
fn ordinary_door(cell: &Cell, x: u8, y: u8, layers: &[u8]) -> Option<([u8; 4], u8)> {
    let ([first, rest @ ..], []) = layers.as_chunks::<4>() else {
        return None;
    };
    let tile = |word: &[u8; 4]| {
        cell.tiles
            .get(usize::try_from(u32::from_le_bytes(*word)).ok()?)
    };
    let [cx, cy] = cell.origin;
    if cx >= 128 || !tile(first)?.plain() {
        return None;
    }
    let mut wall = 0;
    let mut frame = false;
    let mut door = false;
    let mut clear = !tile(first)?.blocks_glass;
    for (i, layer) in rest.iter().enumerate() {
        let part = tile(layer)?;
        clear &= !part.blocks_glass && !part.special_door;
        if part.multipart
            || part.floor
            || part.switch
            || part.countertop
            || part.special_surface
            || part.profile != 0
            || part.pane != 0
            || part.frame != 0
        {
            return None;
        }
        if door {
            if i + 1 != rest.len()
                || !part.rug
                || !part.attached_floor
                || part.skip
                || part.walls != 0
                || part.overlay
                || part.decoration
            {
                return None;
            }
        } else if part.door != 0 {
            // The legacy explicit-control list has no initial-open bit.
            // Paired open variants are handled by the all-floor index.
            if part.leaf_open
                || part.door != wall
                || part.attachment != wall
                || !part.door_material
                || !part.door_sound
                || !part.named_door
                || part.overlay
                || part.decoration
                || part.door_wall != 0
                || part.door_frame != 0
            {
                return None;
            }
            door = true;
        } else if part.skip || part.blocks_glass {
            return None;
        } else if (part.decoration && !part.overlay && part.walls == 0)
            || (part.overlay && wall != 0 && part.attachment == wall && !part.decoration)
        {
            continue;
        } else if wall == 0
            && matches!(part.door_wall, 1 | 2)
            && part.door_wall == part.walls
            && !part.overlay
            && !part.decoration
        {
            wall = part.door_wall;
        } else if wall != 0
            && part.door_frame == wall
            && !frame
            && part.attachment == wall
            && !part.overlay
            && !part.decoration
        {
            frame = true;
        } else {
            return None;
        }
    }
    door.then_some((
        [cx | (u8::from(frame) << 7), x, cy, y],
        if clear { wall } else { 0 },
    ))
}

/// One cell's temporary glass landing classifications and panes on level zero.
struct Windows {
    /// X-major ground-level squares used when resolving each opposite side.
    surfaces: Vec<Surface>,
    /// Only same-cell neighbors can be verified before releasing this scratch space.
    /// The flag distinguishes a non-diamond floor overlay for legacy compatibility.
    panes: Vec<(Pane, bool)>,
    /// Statically operable panes with an optional immediately attached curtain.
    controls: Vec<([u8; 4], u8)>,
    /// Room membership on either side of an operable window prefix.
    interiors: Vec<([u8; 4], u8)>,
}

/// Resolves the exact pane index and each side's static glass eligibility.
impl Windows {
    /// Creates an empty 256 by 256 ground-level buffer.
    fn new() -> Self {
        Self {
            surfaces: vec![Surface::Unknown; 65536],
            panes: Vec::new(),
            controls: Vec::new(),
            interiors: Vec::new(),
        }
    }

    /// Inspects `layers` at ground position `x`, `y` in `cell`.
    ///
    /// # Errors
    ///
    /// Rejects missing local ordinals, malformed records and inconsistent bounds.
    fn visit(&mut self, cell: &Cell, x: u8, y: u8, layers: &[u8]) -> Result<()> {
        let tile = |word: &[u8; 4]| {
            let idx = usize::try_from(u32::from_le_bytes(*word)).map_err(|_| invalid())?;
            cell.tiles.get(idx).ok_or_else(invalid)
        };
        let ([first, rest @ ..], []) = layers.as_chunks::<4>() else {
            return Err(invalid());
        };
        let floor = tile(first)?;
        if !floor.floor
            || !floor.diamond
            || floor.blocks_glass
            || floor.skip
            || floor.special_surface
        {
            return Ok(());
        }
        let index = usize::from(u16::from_be_bytes([x, y]));
        if let [first, tail @ ..] = rest
            && let bed = tile(first)?
            && bed.bed
            && bed.solid_trans
            && !bed.skip
            && !bed.floor
        {
            let simple = match tail {
                [] => true,
                [word] => {
                    let curtain = tile(word)?;
                    curtain.curtain
                        && !curtain.skip
                        && !curtain.floor
                        && !curtain.blocks_glass
                        && !curtain.special_surface
                }
                _ => false,
            };
            if simple && !bed.special_surface {
                *self.surfaces.get_mut(index).ok_or_else(invalid)? = Surface::Bed;
                return Ok(());
            }
        }
        let mut frame = 0;
        let mut pane = 0;
        let mut opening = None;
        let mut simple = true;
        let mut overlay_floor = false;
        let mut flags = 0;
        let mut stairs = false;
        for (i, word) in rest.iter().enumerate() {
            let part = tile(word)?;
            if part.special_surface {
                if part.blocks_glass {
                    return Ok(());
                }
                // A plain stair preserves a clear landing. Omit mixed
                // stair/furniture cases from the new blocked subset.
                stairs = true;
            }
            if (part.solid || part.solid_trans)
                && part.movable
                && part.blocks_placement
                && !part.skip
                && !part.floor
                && !part.overlay
                && !part.decoration
                && !part.countertop
                && part.carton == 0
                && part.upper == 0
            {
                flags |= HOST_BLOCKED;
                // A furnishing before the pane could change its object index.
                if pane == 0 {
                    simple = false;
                }
                continue;
            }
            if i == 0
                && part.floor
                && part.decoration
                && !part.diamond
                && !part.blocks_glass
                && !part.skip
            {
                overlay_floor = true;
                continue;
            }
            if part.blocks_glass || part.floor || (part.skip && part.frame == 0 && part.pane == 0) {
                return Ok(());
            }
            if i == 0
                && part.rug
                && part.attached_floor
                && part.movable
                && !part.overlay
                && !part.decoration
                && !part.skip
                && !part.countertop
            {
                flags |= RUG;
                continue;
            }
            if part.frame != 0 && part.pane == 0 && frame == 0 && !part.overlay {
                frame = part.frame;
            } else if part.pane != 0 {
                if part.pane != frame
                    || pane != 0
                    || !part.closed
                    || !part.smashable
                    || part.overlay
                    || part.attachment != frame
                {
                    return Ok(());
                }
                pane = part.pane;
                if part.opens && !part.permanent {
                    opening = Some(i);
                }
            } else if pane == 0
                && !part.decoration
                && !(frame != 0 && part.overlay && !part.switch && part.attachment == frame)
            {
                simple = false;
            }
        }
        if stairs && flags & HOST_BLOCKED != 0 {
            return Ok(());
        }
        *self.surfaces.get_mut(index).ok_or_else(invalid)? = if flags & HOST_BLOCKED != 0 {
            Surface::Blocked
        } else if overlay_floor {
            Surface::Overlay
        } else {
            Surface::Clear
        };
        if simple && matches!(pane, 1 | 2) {
            let [cx, cy] = cell.origin;
            if let Some(i) = opening {
                let opposite = match pane {
                    1 if x > 0 => Some([x - 1, y, 0]),
                    2 if y > 0 => Some([x, y - 1, 0]),
                    _ => None,
                };
                let host_room = cell.rooms.contains_key(&[x, y, 0]);
                let other_room = opposite.is_some_and(|key| cell.rooms.contains_key(&key));
                let inside = u8::from(host_room) | (u8::from(other_room) << 1);
                // Keep zero as a candidate. A neighboring header can own the room.
                self.interiors.push(([cx, x, cy, y], inside));
                let curtain = match rest.get(i + 1..) {
                    Some([]) => Some(false),
                    Some([word]) => {
                        let part = tile(word)?;
                        (part.drape == pane
                            && part.attachment == pane
                            && part.movable
                            && part.window_object
                            && !part.decoration
                            && !part.overlay
                            && !part.skip
                            && !part.blocks_glass
                            && !part.countertop
                            && !part.special_surface
                            && !part.switch)
                            .then_some(true)
                    }
                    _ => None,
                };
                if let Some(curtain) = curtain {
                    self.controls.push(([cx, x, cy, y], 1 + u8::from(curtain)));
                }
            }
            self.panes
                .push(([cx, x, cy, y, pane | flags], overlay_floor));
        }
        Ok(())
    }

    /// Adds legacy panes to `out` and additional two-sided addresses to `extra`.
    ///
    /// # Errors
    ///
    /// Rejects an oversized address index.
    fn finish(self, out: &mut Vec<Pane>, extra: &mut Vec<Pane>) -> Result<()> {
        for ([a, x, b, y, flags], overlay_floor) in self.panes {
            let face = flags & 3;
            let opposite = match face {
                1 if x > 0 => [x - 1, y],
                2 if y > 0 => [x, y - 1],
                _ => continue,
            };
            let index = usize::from(u16::from_be_bytes(opposite));
            let surface = *self.surfaces.get(index).ok_or_else(invalid)?;
            if out.len() + extra.len() >= 262_144 {
                return Err(invalid());
            }
            match surface {
                Surface::Unknown => continue,
                Surface::Bed if flags == face => out.push([a, x, b, y, face | 4]),
                Surface::Clear if flags == face && !overlay_floor => out.push([a, x, b, y, face]),
                Surface::Bed | Surface::Blocked => {
                    extra.push([a, x, b, y, flags | OPPOSITE_BLOCKED])
                }
                Surface::Clear | Surface::Overlay => extra.push([a, x, b, y, flags]),
            }
        }
        Ok(())
    }

    /// Writes uniquely paired `panes` to `path` and optional additional `extra` sites.
    ///
    /// Optional `masks` hold output paths and two-bit controls or room flags by XY.
    /// Supplemental `facades` are written separately after checking both
    /// endpoints against all retained windows and storage.
    ///
    /// No landing square can also be one of the storage `records` or furniture
    /// `sites`. Returns the retained endpoints so newly admitted storage
    /// cannot invalidate a previously published window address.
    ///
    /// # Errors
    ///
    /// Rejects duplicate origins, inconsistent directions and write failures.
    /// A failed write can leave a partial output.
    fn write(
        mut panes: Vec<Pane>,
        records: &[Record],
        sites: &[Site],
        path: &Path,
        extra: Option<(Vec<Pane>, &Path)>,
        masks: [Option<PaneMask<'_>>; 2],
        facades: Option<(&Path, Vec<Pane>)>,
    ) -> Result<HashSet<[u8; 5]>> {
        panes.sort_unstable();
        if panes
            .windows(2)
            .any(|p| matches!(p, [a,b] if a.get(..4) == b.get(..4)))
        {
            return Err(invalid());
        }
        let landing = |[a, x, b, y, flags]: Pane| match flags & 3 {
            1 if x > 0 => Some([a, x - 1, b, y, 0]),
            2 if y > 0 => Some([a, x, b, y - 1, 0]),
            _ => None,
        };
        let mut counts = HashMap::new();
        for &pane in &panes {
            let key = landing(pane).ok_or_else(invalid)?;
            *counts.entry(key).or_insert(0_u32) += 1;
        }
        panes.retain(|&pane| {
            landing(pane).is_some_and(|key| {
                counts.get(&key) == Some(&1)
                    && records.binary_search_by(|row| row[..5].cmp(&key)).is_err()
                    && sites.binary_search_by(|row| row[..5].cmp(&key)).is_err()
            })
        });
        let host = |[a, x, b, y, _]: Pane| [a, x, b, y, 0];
        let mut endpoints = HashSet::new();
        let mut reserve = |sites: &[Pane]| -> Result<()> {
            for &pane in sites {
                endpoints.insert(host(pane));
                endpoints.insert(landing(pane).ok_or_else(invalid)?);
            }
            Ok(())
        };
        reserve(&panes)?;
        if let Some((mut additions, destination)) = extra {
            // Either endpoint can receive glass. Keep all existing identities
            // and omit new pairs sharing a tile with any other candidate.
            counts.clear();
            for &pane in panes.iter().chain(&additions) {
                for key in [host(pane), landing(pane).ok_or_else(invalid)?] {
                    *counts.entry(key).or_default() += 1;
                }
            }
            additions.retain(|&pane| {
                landing(pane).is_some_and(|other| {
                    [host(pane), other].iter().all(|key| {
                        counts.get(key) == Some(&1)
                            && records.binary_search_by(|row| row[..5].cmp(key)).is_err()
                            && sites.binary_search_by(|row| row[..5].cmp(key)).is_err()
                    })
                })
            });
            additions.sort_unstable();
            reserve(&additions)?;
            if let Some((path, mut sites_to_check)) = facades {
                for &site in &sites_to_check {
                    for key in [host(site), landing(site).ok_or_else(invalid)?] {
                        *counts.entry(key).or_default() += 1;
                    }
                }
                sites_to_check.retain(|&site| {
                    landing(site).is_some_and(|other| {
                        [host(site), other].iter().all(|key| {
                            counts.get(key) == Some(&1)
                                && records.binary_search_by(|row| row[..5].cmp(key)).is_err()
                                && sites.binary_search_by(|row| row[..5].cmp(key)).is_err()
                        })
                    })
                });
                sites_to_check.sort_unstable();
                reserve(&sites_to_check)?;
                File::create_new(path)?.write_all(sites_to_check.as_flattened())?;
            }
            for (path, flags) in masks.into_iter().flatten() {
                let mut packed = vec![0_u8; (panes.len() + additions.len()).div_ceil(4)];
                for (i, &[a, x, b, y, _]) in panes.iter().chain(&additions).enumerate() {
                    if let Some(&v) = flags.get(&[a, x, b, y]) {
                        *packed.get_mut(i / 4).ok_or_else(invalid)? |= v << (2 * (i % 4));
                    }
                }
                File::create_new(path)?.write_all(&packed)?;
            }
            File::create_new(destination)?.write_all(additions.as_flattened())?;
            writeln!(io::stdout(), "{} additional panes", additions.len())?;
        }
        File::create_new(path)?.write_all(panes.as_flattened())?;
        writeln!(io::stdout(), "{} window sites", panes.len())?;
        Ok(endpoints)
    }
}

/// Identifies a permanent commercial pane or a window following a wall-mounted object.
///
/// Excludes ambiguous layers and multiple panes in a single stack.
/// The result contains the checked address for `cell`, local `x`, `y` and
/// exact `layers`. An unsupported or ambiguous stack has no address.
fn facade(cell: &Cell, x: u8, y: u8, layers: &[u8]) -> Option<Pane> {
    let get = |word: &[u8; 4]| {
        cell.tiles
            .get(usize::try_from(u32::from_le_bytes(*word)).ok()?)
    };
    let ([first, rest @ ..], []) = layers.as_chunks::<4>() else {
        return None;
    };
    let floor = get(first)?;
    if !floor.floor || !floor.diamond || floor.blocks_glass || floor.skip || floor.special_surface {
        return None;
    }
    let plain = |t: &Tile| {
        (!t.skip || t.frame != 0 || t.pane != 0)
            && !t.floor
            && !t.blocks_glass
            && !t.countertop
            && !t.special_surface
            && !t.switch
    };
    let [a, b] = cell.origin;
    let (pane, flags) = match rest {
        [one] | [_, one] if get(one)?.full_window => {
            if let [word, _] = rest {
                let t = get(word)?;
                if !plain(t)
                    || !t.decoration
                    || !t.attached_floor
                    || t.pane != 0
                    || t.frame != 0
                    || t.movable
                    || t.overlay
                {
                    return None;
                }
            }
            let t = get(one)?;
            if !plain(t)
                || !t.permanent
                || t.opens
                || !t.removes
                || t.frame != t.pane
                || t.overlay
                || t.decoration
                || t.movable
            {
                return None;
            }
            (t, 0)
        }
        [frame, trim, ac, glass, tail @ ..] => {
            let frame = get(frame)?;
            let trim = get(trim)?;
            let ac = get(ac)?;
            let t = get(glass)?;
            if !plain(frame)
                || frame.frame != t.pane
                || frame.pane != 0
                || frame.overlay
                || frame.decoration
                || frame.movable
                || !plain(trim)
                || !trim.overlay
                || trim.attachment != t.pane
                || trim.pane != 0
                || trim.frame != 0
                || trim.decoration
                || trim.movable
                || !plain(ac)
                || !ac.conditioner
                || !ac.wall_object
                || ac.attachment != t.pane
                || ac.pane != 0
                || ac.frame != 0
                || ac.overlay
                || ac.decoration
                || !ac.movable
                || !plain(t)
                || !t.closed
                || t.permanent
                || !t.opens
                || t.attachment != t.pane
                || t.frame != 0
                || t.overlay
                || t.decoration
            {
                return None;
            }
            let curtain = match tail {
                [] => false,
                [word] => {
                    let c = get(word)?;
                    if !plain(c)
                        || c.drape != t.pane
                        || c.attachment != t.pane
                        || !c.movable
                        || !c.window_object
                        || c.decoration
                        || c.overlay
                        || c.pane != 0
                        || c.frame != 0
                    {
                        return None;
                    }
                    true
                }
                _ => return None,
            };
            let other = match t.pane {
                1 => [x.checked_sub(1)?, y, 0],
                2 => [x, y.checked_sub(1)?, 0],
                _ => return None,
            };
            let host = cell.rooms.contains_key(&[x, y, 0]);
            let neighbor = cell.rooms.contains_key(&other);
            (
                t,
                4 | (u8::from(curtain) << 3) | (u8::from(host) << 4) | (u8::from(neighbor) << 5),
            )
        }
        _ => return None,
    };
    if !pane.smashable || !matches!(pane.pane, 1 | 2) {
        return None;
    }
    Some([a, x, b, y, pane.pane | flags])
}

/// Temporary cross-cell wall edges keyed by world X, Y and the raw floor byte.
///
/// Only interaction verdicts for indexed endpoints leave the scanner.
#[derive(Default)]
struct Barriers(HashMap<(u16, u16, u8), u8>);

/// Resolves facing edges between pairs of same-floor neighbors.
impl Barriers {
    /// Records a nonzero edge mask from `cell` at local `position` using `layers`.
    ///
    /// # Errors
    ///
    /// Rejects invalid tile references, duplicate edges and oversized scans.
    fn visit(&mut self, cell: &Cell, position: [u8; 3], layers: &[u8]) -> Result<()> {
        let edges = cell.edges(layers)?;
        if edges != 0 {
            let [cx, cy] = cell.origin;
            let [x, y, z] = position;
            let key = (u16::from_be_bytes([cx, x]), u16::from_be_bytes([cy, y]), z);
            if self.0.len() >= 4_194_304 || self.0.insert(key, edges).is_some() {
                return Err(invalid());
            }
        }
        Ok(())
    }

    /// Computes blocked actor directions for one indexed endpoint at `x`, `y`, `z`.
    ///
    /// The west face belongs to the greater X and the north face to the
    /// greater Y. On a diagonal each endpoint contributes two facing edges.
    /// Bits ascend in row order from northwest to southeast, omitting center.
    fn mask(&self, x: u16, y: u16, z: u8) -> u8 {
        let edge = |x, y, bit| self.0.get(&(x, y, z)).is_some_and(|edges| edges & bit != 0);
        let mut mask = 0;
        for (bit, (dx, dy)) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ]
        .into_iter()
        .enumerate()
        {
            let (Some(ax), Some(ay)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                continue;
            };
            let west = ax != x && (edge(ax.max(x), y, 1) || edge(ax.max(x), ay, 1));
            let north = ay != y && (edge(x, ay.max(y), 2) || edge(ax, ay.max(y), 2));
            if west || north {
                mask |= 1 << bit;
            }
        }
        mask
    }

    /// Writes one mask per address to `path` in sorted `records` then `sites` order.
    ///
    /// # Errors
    ///
    /// Returns exclusive creation and write failures. A partial output can remain.
    fn write(&self, path: &Path, records: &[Record], sites: &[Site]) -> Result<()> {
        let mut masks = Vec::with_capacity(records.len() + sites.len());
        for &[a, b, c, d, z, ..] in records {
            masks.push(self.mask(u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]), z));
        }
        for &[a, b, c, d, z, ..] in sites {
            masks.push(self.mask(u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]), z));
        }
        File::create_new(path)?.write_all(&masks)
    }
}

/// Groups same-level neighbors of `cartons` by cell, including across boundaries.
fn neighbors(cartons: &[Site]) -> HashMap<[u8; 2], HashSet<[u8; 3]>> {
    let mut groups = HashMap::new();
    for &[cx, x, cy, y, z, _] in cartons {
        for dx in -1..=1 {
            for dy in -1..=1 {
                if (dx, dy) == (0, 0) {
                    continue;
                }
                let Some(nx) = u16::from_be_bytes([cx, x]).checked_add_signed(dx) else {
                    continue;
                };
                let Some(ny) = u16::from_be_bytes([cy, y]).checked_add_signed(dy) else {
                    continue;
                };
                let [a, u] = nx.to_be_bytes();
                let [b, v] = ny.to_be_bytes();
                groups
                    .entry([a, b])
                    .or_insert_with(HashSet::new)
                    .insert([u, v, z]);
            }
        }
    }
    groups
}

/// Revisits only cells around known `sites` in `map` and appends confirmed bare floors.
///
/// The same sprite `tiles` and cell-local dictionaries apply on both passes.
///
/// # Errors
///
/// Rejects unreadable or malformed cells and duplicate coordinates.
fn include_floors(map: &Path, tiles: &HashMap<String, Tile>, sites: &mut Vec<Site>) -> Result<()> {
    for ([cx, cy], wanted) in neighbors(sites) {
        let header = map.join(format!("{cx}_{cy}.lotheader"));
        if !header.try_exists()? {
            continue;
        }
        let cell = Cell::parse(&read(&header)?, [cx, cy], tiles)?;
        let pack = read(&map.join(format!("world_{cx}_{cy}.lotpack")))?;
        cell.scan(&pack, |layers, position| {
            if layers.len() <= 12
                && wanted.contains(&position)
                && let Some(site @ [_, _, _, _, _, 0]) = cell.site(layers, position)
            {
                sites.push(site);
            }
            Ok(())
        })?;
    }
    sites.sort_unstable();
    if sites
        .windows(2)
        .any(|pair| matches!(pair, [a,b] if a.get(..5) == b.get(..5)))
    {
        return Err(invalid());
    }
    Ok(())
}

/// Compact static movement flags and cross-cell validation.
mod map_collision;

/// Initial square counts and independent single-wall ownership.
mod map_structures;

/// Row runs for indoor flooring and supported lamp placements.
mod map_sites;

/// Independent placement and address coverage of a checked base map.
mod map_audit;

/// Single-leaf door discovery and endpoint validation.
mod map_doors;

/// Complete room rectangles shared by floor-aware discovery passes.
mod map_rooms;

/// Shared base-map object addresses for all placement families.
mod map_order;

/// Stationary storage projected onto the shared object order.
mod map_storage;

/// Independent window discovery across the full signed floor range.
mod window_floors;

/// Scans one unmodified Build 42.23.0 map from a local media path.
///
/// # Errors
///
/// Rejects unexpected arguments, incomplete maps, malformed records,
/// duplicate addresses and output paths that could overwrite an existing file.
fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let media = args.next().ok_or_else(invalid)?;
    if media == "--collision" || media == "--structures" {
        let structures = media == "--structures";
        let media = args.next().ok_or_else(invalid)?;
        let data = args.next().ok_or_else(invalid)?;
        let output = args.next().ok_or_else(invalid)?;
        if args.next().is_some() {
            return Err(invalid());
        }
        if structures {
            return map_structures::run(Path::new(&media), Path::new(&data), Path::new(&output));
        }
        return map_collision::run(Path::new(&media), Path::new(&data), Path::new(&output));
    }
    if media == "--sites" {
        let media = args.next().ok_or_else(invalid)?;
        let output = args.next().ok_or_else(invalid)?;
        if args.next().is_some() {
            return Err(invalid());
        }
        return map_sites::run(Path::new(&media), Path::new(&output));
    }
    if media == "--window-floors" {
        let media = args.next().ok_or_else(invalid)?;
        let data = args.next().ok_or_else(invalid)?;
        let output = args.next().ok_or_else(invalid)?;
        if args.next().is_some() {
            return Err(invalid());
        }
        return window_floors::run(Path::new(&media), Path::new(&data), Path::new(&output));
    }
    if media == "--doors" {
        let media = args.next().ok_or_else(invalid)?;
        let output = args.next().ok_or_else(invalid)?;
        let panels = args.next();
        let controls = args.next();
        if args.next().is_some() {
            return Err(invalid());
        }
        return map_doors::run(
            Path::new(&media),
            Path::new(&output),
            panels.as_deref().map(Path::new),
            controls.as_deref().map(Path::new),
        );
    }
    if media == "--audit" {
        let media = args.next().ok_or_else(invalid)?;
        let data = args.next().ok_or_else(invalid)?;
        let detail = args.next();
        if detail.as_deref().is_some_and(|s| s != "--by-cell") || args.next().is_some() {
            return Err(invalid());
        }
        return map_audit::run(Path::new(&media), Path::new(&data), detail.is_some());
    }
    let output = args.next().ok_or_else(invalid)?;
    let cartons = args.next();
    let access = args.next();
    let windows = args.next();
    let sides = args.next();
    let doors = args.next();
    let controls = args.next();
    let openings = args.next();
    let visuals = args.next();
    let coverage = args.next();
    let interiors = args.next();
    let facades = args.next();
    let unstocked = args.next();
    let troughs = args.next();
    let racks = args.next();
    if args.next().is_some() {
        return Err(invalid());
    }
    let media = Path::new(&media).canonicalize()?;
    let output = Path::new(&output);
    let cartons = cartons.as_deref().map(Path::new);
    let access = access.as_deref().map(Path::new);
    let windows = windows.as_deref().map(Path::new);
    let sides = sides.as_deref().map(Path::new);
    let doors = doors.as_deref().map(Path::new);
    let controls = controls.as_deref().map(Path::new);
    let openings = openings.as_deref().map(Path::new);
    let visuals = visuals.as_deref().map(Path::new);
    let coverage = coverage.as_deref().map(Path::new);
    let interiors = interiors.as_deref().map(Path::new);
    let facades = facades.as_deref().map(Path::new);
    let unstocked = unstocked.as_deref().map(Path::new);
    let troughs = troughs.as_deref().map(Path::new);
    let racks = racks.as_deref().map(Path::new);
    for path in [
        Some(output),
        cartons,
        access,
        windows,
        sides,
        doors,
        controls,
        openings,
        visuals,
        coverage,
        interiors,
        facades,
        unstocked,
        troughs,
        racks,
    ]
    .into_iter()
    .flatten()
    {
        let parent = path.parent().ok_or_else(invalid)?.canonicalize()?;
        if parent.starts_with(media.parent().ok_or_else(invalid)?) || path.try_exists()? {
            return Err(invalid());
        }
    }
    let tiles = definitions(&media)?;
    let map = media.join("maps").join("Muldraugh, KY");
    if !std::str::from_utf8(&read(&map.join("map.info"))?)
        .map_err(|_| invalid())?
        .lines()
        .any(|line| line.trim() == "fixed2x=true")
    {
        return Err(invalid());
    }
    let mut records = Vec::new();
    let mut appearances = Vec::new();
    let mut ordered_slots = Vec::new();
    let mut feeders = Vec::new();
    let mut complete: Coverage = [[0; 10]; 63];
    let mut sites = Vec::new();
    let mut barriers = Barriers::default();
    let mut panes = Vec::new();
    let mut additional = Vec::new();
    let mut door_sites = Vec::new();
    let mut window_controls = HashMap::new();
    let mut window_interiors = HashMap::new();
    let mut facade_panes = Vec::new();
    let mut count = 0;
    for entry in fs::read_dir(&map)? {
        let path = entry?.path();
        if path.extension().is_none_or(|ext| ext != "lotheader") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .ok_or_else(invalid)?;
        let (a, b) = name.split_once('_').ok_or_else(invalid)?;
        let origin = [
            a.parse().map_err(|_| invalid())?,
            b.parse().map_err(|_| invalid())?,
        ];
        let cell = Cell::parse(&read(&path)?, origin, &tiles)
            .map_err(|e| Error::new(e.kind(), format!("cell {name} header: {e}")))?;
        let mut ground = windows.map(|_| Windows::new());
        let mut candidates = Vec::new();
        cell.scan(
            &read(&map.join(format!("world_{name}.lotpack")))?,
            |layers, position| {
                let start = records.len();
                cell.storage_rows(layers, position, &mut records, unstocked.is_some())?;
                if unstocked.is_some() {
                    map_storage::collect(
                        &cell,
                        layers,
                        position,
                        &mut ordered_slots,
                        &mut feeders,
                    )?;
                }
                if visuals.is_some()
                    && let [x, y, 0] = position
                    && let Some(site) =
                        cell.appearance(x, y, layers, records.get(start..).ok_or_else(invalid)?)
                {
                    if appearances.len() >= 65536 {
                        return Err(invalid());
                    }
                    appearances.push(site);
                }
                if access.is_some() && layers.len() > 4 {
                    barriers.visit(&cell, position, layers)?;
                }
                if let Some(ground) = &mut ground
                    && let [x, y, 0] = position
                {
                    ground.visit(&cell, x, y, layers)?;
                    if facades.is_some()
                        && layers.len() >= 8
                        && let Some(site) = facade(&cell, x, y, layers)
                    {
                        candidates.push(site);
                    }
                    if doors.is_some()
                        && layers.len() >= 12
                        && let Some(address) = ordinary_door(&cell, x, y, layers)
                    {
                        if door_sites.len() >= 131_072 {
                            return Err(invalid());
                        }
                        door_sites.push(address);
                    }
                }
                if cartons.is_some()
                    && (8..=16).contains(&layers.len())
                    && let Some(site @ [_, _, _, _, _, 1..=15]) = cell.site(layers, position)
                {
                    if sites.len() >= 65_536 {
                        return Err(invalid());
                    }
                    sites.push(site);
                }
                Ok(())
            },
        )
        .map_err(|e| Error::new(e.kind(), format!("cell {name} pack: {e}")))?;
        if let Some(ground) = ground {
            for site @ [_, x, _, y, flags] in candidates {
                let other = match flags & 3 {
                    1 if x > 0 => [x - 1, y],
                    2 if y > 0 => [x, y - 1],
                    _ => continue,
                };
                let slot = usize::from(u16::from_be_bytes(other));
                if matches!(
                    ground.surfaces.get(slot),
                    Some(Surface::Clear | Surface::Overlay)
                ) {
                    if facade_panes.len() >= 262_144 {
                        return Err(invalid());
                    }
                    facade_panes.push(site);
                }
            }
            for (destination, source, values) in [
                (openings, &ground.controls, &mut window_controls),
                (interiors, &ground.interiors, &mut window_interiors),
            ] {
                if destination.is_none() {
                    continue;
                }
                for &(key, flags) in source {
                    if values.len() >= 262_144 || values.insert(key, flags).is_some() {
                        return Err(invalid());
                    }
                }
            }
            ground.finish(&mut panes, &mut additional)?;
        }
        if coverage.is_some() {
            mark_complete(&mut complete, origin)?;
        }
        count += 1;
    }
    if count != 4065 {
        return Err(invalid());
    }
    records.sort_unstable();
    if records
        .windows(2)
        .any(|pair| matches!(pair, [a,b] if a.get(..7) == b.get(..7)))
    {
        return Err(invalid());
    }
    if let Some(path) = cartons {
        let boxes = sites.len();
        include_floors(&map, &tiles, &mut sites)?;
        File::create_new(path)?.write_all(sites.as_flattened())?;
        writeln!(
            io::stdout(),
            "{boxes} furniture sites, {} empty neighbors",
            sites.len() - boxes
        )?;
    }
    if let Some(path) = visuals {
        appearances.sort_unstable();
        File::create_new(path)?.write_all(appearances.as_flattened())?;
    }
    if let Some(path) = windows {
        if interiors.is_some() || facades.is_some() {
            window_floors::ground_rooms(
                &map,
                panes.iter().chain(&additional),
                &mut window_interiors,
                &mut facade_panes,
            )?;
        }
        // Preserve the established map first. Additional storage can only
        // occupy squares left over after all legacy indexes are resolved.
        let existing = records
            .iter()
            .copied()
            .filter(|[_, _, _, _, _, _, _, profile, _]| profile & UNSTOCKED == 0)
            .collect::<Vec<_>>();
        let endpoints = Windows::write(
            panes,
            &existing,
            &sites,
            path,
            sides.map(|path| (additional, path)),
            [
                openings.map(|path| (path, window_controls)),
                interiors.map(|path| (path, window_interiors)),
            ],
            facades.map(|path| (path, facade_panes)),
        )?;
        records.retain(|&[a, x, b, y, z, _, _, profile, _]| {
            let key = [a, x, b, y, z];
            profile & UNSTOCKED == 0
                || (!endpoints.contains(&key)
                    && sites.binary_search_by(|row| row[..5].cmp(&key)).is_err())
        });
    }
    if unstocked.is_some() {
        let rows = map_storage::merge(&mut records, ordered_slots, &sites)?;
        if let Some(path) = racks {
            File::create_new(path)?.write_all(rows.as_flattened())?;
        }
    }
    if let Some(path) = troughs {
        let links = map_storage::links(feeders, &records)?;
        File::create_new(path)?.write_all(links.as_flattened())?;
    }
    let policy = separate_policy(&mut records, unstocked.is_some());
    if let Some(path) = unstocked {
        File::create_new(path)?.write_all(&policy)?;
    }
    if let Some(path) = access {
        barriers.write(path, &records, &sites)?;
    }
    if let Some(path) = doors {
        door_sites.sort_unstable();
        if door_sites
            .windows(2)
            .any(|p| matches!(p, [a,b] if a.0 == b.0))
        {
            return Err(invalid());
        }
        let addresses = door_sites.iter().map(|(key, _)| *key).collect::<Vec<_>>();
        File::create_new(path)?.write_all(addresses.as_flattened())?;
        if let Some(path) = controls {
            let packed = door_sites
                .chunks(4)
                .map(|row| {
                    row.iter()
                        .rev()
                        .fold(0, |byte, (_, edge)| (byte << 2) | edge)
                })
                .collect::<Vec<u8>>();
            File::create_new(path)?.write_all(&packed)?;
        }
        writeln!(io::stdout(), "{} ordinary doors", door_sites.len())?;
    }
    File::create_new(output)?.write_all(records.as_flattened())?;
    if let Some(path) = coverage {
        File::create_new(path)?.write_all(complete.as_flattened())?;
    }
    writeln!(io::stdout(), "{count} cells, {} slots", records.len())
}

/// Standalone checks for map metadata, runs and object placement.
#[cfg(test)]
#[path = "tests/discover_map.rs"]
mod tests;
