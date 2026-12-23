//! Offline Build 42.23.0 stationary container discovery for the unmodified map.
//!
//! The standalone tool produces only candidate addresses and local policy codes.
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

/// Tile coordinates and a local furniture variant, zero for an empty neighbor.
type Site = [u8; 6];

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

/// Static facts needed to count objects and candidate slots on a square.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Tile {
    /// Unresolved or special object whose insertion is outside this subset.
    skip: bool,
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
    /// Existing countertop anchors suppress subsequent countertop objects.
    anchor: bool,
    /// Countertop decoration or standalone object depending on earlier anchors.
    countertop: bool,
    /// Local primary profile, with zero meaning no supported container.
    profile: u8,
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
        let capacity = || value.parse::<u8>().map(|n| n.max(1)).map_err(|_| invalid());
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
                }
            }
            "CustomName" if value == "Mannequin" => self.skip = true,
            "IsoType"
                if !matches!(
                    value,
                    "IsoClothingWasher" | "IsoClothingDryer" | "IsoCombinationWasherDryer"
                ) =>
            {
                self.skip = true
            }
            "StackReplaceTileOffset" => {
                if self.replacement == 0 || value.parse::<i8>().ok() != Some(self.replacement) {
                    self.skip = true;
                } else {
                    self.upper = match (self.carton, self.replacement) {
                        (6..=7, -2) | (8..=11, -4) => 2,
                        _ => 1,
                    };
                }
            }
            "tree" | "WallSE" | "attachedSE" | "doorN" | "doorW" | "windowN" | "windowW"
            | "WindowN" | "WindowW" | "DoubleDoor" | "GarageDoor" | "signal" | "CustomItem"
            | "EntityScript" | "EntityScriptName" => self.skip = true,
            _ => {}
        }
        Ok(())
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
                    tile.street_edge = file == "newtiledefinitions"
                        && sheet == "blends_street_01"
                        && (8..=11).contains(&i);
                    if file == "newtiledefinitions" {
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
                for _ in 0..r.count(1024)? {
                    target.property(r.line()?, r.line()?)?;
                }
            }
        }
        if !r.0.is_empty() {
            return Err(invalid());
        }
    }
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
    /// Room hints by local (x, y, z), used only for policy choices.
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
                if profile != 0 {
                    for dx in x.max(0)..end_x.min(256) {
                        for dy in y.max(0)..end_y.min(256) {
                            budget = budget.checked_sub(1).ok_or_else(invalid)?;
                            let key = [
                                u8::try_from(dx).map_err(|_| invalid())?,
                                u8::try_from(dy).map_err(|_| invalid())?,
                                z,
                            ];
                            rooms.entry(key).or_insert(profile);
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
        let start = out.len();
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
            if tile.skip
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
            if tile.profile != 0 || tile.freezer {
                let [cx, cy] = self.origin;
                let [x, y, z] = position;
                let room = self.rooms.get(&position).copied().unwrap_or_default();
                let profile = match (tile.profile, room) {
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
        Ok(())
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

/// Scans one unmodified Build 42.23.0 map from a local media path.
///
/// # Errors
///
/// Rejects unexpected arguments, incomplete maps, malformed records,
/// duplicate addresses and output paths that could overwrite an existing file.
fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let media = args.next().ok_or_else(invalid)?;
    let output = args.next().ok_or_else(invalid)?;
    let cartons = args.next();
    if args.next().is_some() {
        return Err(invalid());
    }
    let media = Path::new(&media).canonicalize()?;
    let output = Path::new(&output);
    let cartons = cartons.as_deref().map(Path::new);
    for path in [Some(output), cartons].into_iter().flatten() {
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
    let mut sites = Vec::new();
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
        cell.scan(
            &read(&map.join(format!("world_{name}.lotpack")))?,
            |layers, position| {
                cell.square(layers, position, &mut records)?;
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
    File::create_new(output)?.write_all(records.as_flattened())?;
    writeln!(io::stdout(), "{count} cells, {} slots", records.len())
}

/// Standalone checks for map metadata, runs and object placement.
#[cfg(test)]
#[path = "tests/discover_map.rs"]
mod tests;
