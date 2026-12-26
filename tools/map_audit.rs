//! Independent, read-only census of Build 42 base-map placements.
//!
//! The denominator uses raw sprite declarations, never the discovery
//! predicates or entries in the embedded indices. See map-audit.md.

use super::{Input, Tile, invalid, read};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{self, Result, Write},
    path::Path,
};

/// Grid evidence for a passive container declaration.
#[derive(Clone, Copy, Default)]
struct Trough {
    /// Local ephemeral sprite group, absent for ordinary constructors.
    group: Option<u16>,
    /// Inward distance to the final sprite of the same group.
    delta: [u8; 2],
}

/// Raw sprite information retained only during the local audit.
#[derive(Clone, Copy, Default)]
struct Sprite {
    /// Presence in the initialized sprite name table.
    known: bool,
    /// Position in the transient container-key dictionary.
    primary: Option<usize>,
    /// Passive container metadata, independent of inventory support.
    trough: Option<Trough>,
    /// Freezer declarations are independent of primary types.
    freezer: bool,
    /// The client omits these plant pseudo-containers.
    crop: bool,
    /// Ordinary or multipart leaf direction, west 1, north 2.
    door: u8,
    /// Name of the current sprite selects the fence health profile.
    fence: bool,
    /// Original double-door role or garage role offset by eight.
    segment: u8,
    /// Garage interior side independent of any room lookup.
    side: bool,
    /// Glass direction, distinct from an uppercase window frame.
    glass: u8,
    /// Alternate sprite offsets for smashed and removed glass.
    variants: [i32; 2],
    /// Alternate glass variant recognized by the vanilla client loader.
    broken: bool,
    /// A removed-glass alias takes precedence over a smashed alias.
    removed: bool,
    /// Independent class-specific construction before overlay processing.
    object: bool,
    /// A wall sprite can absorb an additional matching frame.
    wall: bool,
    /// A floor carrying components must be removed before a replacement.
    entity: bool,
    /// Trees replace the preceding tree at a position.
    tree: bool,
    /// Only vegetation trees require a natural base.
    planted: bool,
    /// This sprite supplies a natural tree surface.
    natural: bool,
    /// Declares a replacement stack.
    stack: bool,
    /// Script handler or custom object construction.
    scripted: bool,
    /// Property hints for order projection and explanations of missed sites.
    hints: Tile,
}

/// One raw declaration or inferred glass variant per sprite name.
type Dictionary = HashMap<String, Sprite>;

/// Reads the seven Build 42 definition files, independently of the discovery filter.
///
/// Stores only temporary dictionary ordinals in `types`. Names are never
/// written to the report. Later definitions replace and patches update.
///
/// # Errors
///
/// Rejects invalid files, excessive counts and malformed properties.
fn dictionary(media: &Path, types: &mut Vec<String>) -> Result<Dictionary> {
    let mut sprites = Dictionary::new();
    let mut groups = HashMap::<_, (u16, [u8; 2])>::new();
    for file in [
        "newtiledefinitions",
        "tiledefinitions_erosion",
        "tiledefinitions_overlays",
        "tiledefinitions_b42chunkcaching",
        "tiledefinitions_noiseworks.patch",
        "jumbo_trees_big",
        "jumbo_trees",
    ] {
        let data = read(&media.join("tile_definitions").join(format!("{file}.tiles")))?;
        let mut src = Input(&data);
        src.header(b"tdef")?;
        for _ in 0..src.count(1024)? {
            let sheet = src.line()?;
            src.line()?;
            src.take(12)?;
            for ordinal in 0..src.count(1024)? {
                let key = format!("{sheet}_{ordinal}");
                let mut sprite = Sprite {
                    known: true,
                    fence: key.contains("fences"),
                    planted: sheet.starts_with("vegetation_trees"),
                    natural: sheet.starts_with("blends_natural"),
                    hints: Tile {
                        special_door: key.contains("fences"),
                        ..Tile::default()
                    },
                    ..Sprite::default()
                };
                let patch = file.ends_with(".patch");
                if patch && let Some(base) = sprites.get(&key) {
                    sprite = *base;
                }
                let mut family = [sheet, "", "", ""];
                let mut feeding = false;
                let mut grid = None;
                for _ in 0..src.count(1024)? {
                    let (property, value) = (src.line()?, src.line()?);
                    match property {
                        "InteriorSide" => sprite.side = true,
                        "GroupName" => family[1] = value,
                        "CustomName" => family[2] = value,
                        "Facing" => family[3] = value,
                        "SpriteGridPos" => grid = Some(value),
                        "IsoType" if value == "IsoFeedingTrough" => feeding = true,
                        "DoubleDoor" => {
                            sprite.segment = value
                                .parse::<u8>()
                                .ok()
                                .filter(|v| (1..=8).contains(v))
                                .ok_or_else(invalid)?
                        }
                        "GarageDoor" => {
                            sprite.segment = 8 + value
                                .parse::<u8>()
                                .ok()
                                .filter(|v| (1..=6).contains(v))
                                .ok_or_else(invalid)?
                        }
                        "tree" => sprite.tree = true,
                        "wall"
                        | "WallW"
                        | "WallN"
                        | "WallNW"
                        | "WallNWTrans"
                        | "WallWTrans"
                        | "WallNTrans"
                        | "UnbreakableWindowW"
                        | "UnbreakableWindowN"
                        | "UnbreakableWindowNW" => sprite.wall = true,
                        "WindowW" | "WindowN" => sprite.wall = false,
                        "EntityScript" | "EntityScriptName" => sprite.entity = true,
                        "radio" | "signal" | "jukebox" | "lightswitch" | "curtainN"
                        | "curtainS" | "curtainE" | "curtainW" => sprite.object = true,
                        "IsoType" if value == "IsoCombinationWasherDryer" => sprite.object = true,
                        "container"
                            if matches!(
                                value,
                                "barbecue"
                                    | "barbecuepropane"
                                    | "fireplace"
                                    | "campfire"
                                    | "brazier"
                                    | "clothingwasher"
                                    | "clothingdryer"
                                    | "stove"
                                    | "woodstove"
                                    | "microwave"
                                    | "toaster"
                                    | "coffeemaker"
                            ) =>
                        {
                            sprite.object = true
                        }
                        _ => {}
                    }
                    match property {
                        "doorN" => sprite.door |= 2,
                        "doorW" => sprite.door |= 1,
                        "windowN" => sprite.glass |= 2,
                        "windowW" => sprite.glass |= 1,
                        "container" => {
                            let index =
                                types.iter().position(|v| v == value).unwrap_or(types.len());
                            if index == types.len() {
                                if types.len() >= 4096 {
                                    return Err(invalid());
                                }
                                types.push(value.to_owned());
                            }
                            sprite.primary = Some(index);
                            sprite.trough = (value == "trough").then_some(Trough::default());
                            sprite.crop = matches!(
                                value,
                                "fruitbusha"
                                    | "fruitbushb"
                                    | "fruitbushc"
                                    | "fruitbushd"
                                    | "fruitbushe"
                                    | "corn"
                            );
                        }
                        "Freezer" => sprite.freezer = true,
                        "SmashedTileOffset" => {
                            sprite.variants[0] = value.parse().map_err(|_| invalid())?
                        }
                        "GlassRemovedOffset" => {
                            sprite.variants[1] = value.parse().map_err(|_| invalid())?
                        }
                        "StackReplaceTileOffset" => sprite.stack = true,
                        "IsoType" | "EntityScript" | "EntityScriptName" | "CustomItem" => {
                            sprite.scripted = true
                        }
                        _ => {}
                    }
                    sprite.hints.property(property, value)?;
                }
                if !patch || sprites.contains_key(&key) {
                    if sprites.len() >= 131_072 || key.len() > 256 {
                        return Err(invalid());
                    }
                    if feeding {
                        let parse = |s: &str| {
                            s.parse::<u8>()
                                .ok()
                                .filter(|v| *v <= 127)
                                .ok_or_else(invalid)
                        };
                        let pos = match grid {
                            Some(value) => {
                                let (x, y) = value.split_once(',').ok_or_else(invalid)?;
                                [parse(x)?, parse(y)?]
                            }
                            None => [0; 2],
                        };
                        let next = u16::try_from(groups.len()).map_err(|_| invalid())?;
                        let (id, high) = groups
                            .entry(family.map(str::to_owned))
                            .or_insert((next, [0; 2]));
                        high[0] = high[0].max(pos[0]);
                        high[1] = high[1].max(pos[1]);
                        if let Some(t) = &mut sprite.trough {
                            t.group = Some(*id);
                            t.delta = pos;
                        }
                    }
                    sprites.insert(key, sprite);
                }
            }
        }
        if !src.0.is_empty() {
            return Err(invalid());
        }
    }
    let maxima: HashMap<_, _> = groups.into_values().collect();
    for sprite in sprites.values_mut() {
        if let Some(t) = &mut sprite.trough
            && let Some(id) = t.group
        {
            let high = maxima.get(&id).ok_or_else(invalid)?;
            t.delta = [
                high[0].checked_sub(t.delta[0]).ok_or_else(invalid)?,
                high[1].checked_sub(t.delta[1]).ok_or_else(invalid)?,
            ];
        }
    }
    // IsoWorld.registerFakeJumboTree creates this tree outside TDEF.
    sprites.insert(
        "jumbo_tree_01_0".to_owned(),
        Sprite {
            known: true,
            tree: true,
            hints: Tile {
                skip: true,
                blocks_glass: true,
                ..Tile::default()
            },
            ..Sprite::default()
        },
    );
    let mut variants = Vec::new();
    let mut open_doors = Vec::new();
    for (name, sprite) in &sprites {
        if sprite.glass == 0 && sprite.door == 0 {
            continue;
        }
        let (sheet, suffix) = name.rsplit_once('_').ok_or_else(invalid)?;
        let id = suffix.parse::<i32>().map_err(|_| invalid())?;
        if sprite.door != 0 && !sprite.hints.multipart && !sprite.hints.leaf_open {
            let n = id.checked_add(2).ok_or_else(invalid)?;
            open_doors.push((
                format!("{sheet}_{n}"),
                sprite.door,
                sprite.hints.special_door,
            ));
        }
        if sprite.glass == 0 {
            continue;
        }
        for (i, offset) in sprite.variants.into_iter().enumerate() {
            if offset != 0 {
                let n = id.checked_add(offset).ok_or_else(invalid)?;
                variants.push((format!("{sheet}_{n}"), *sprite, i == 1));
            }
        }
    }
    for (name, source, removed) in variants {
        if let Some(target) = sprites.get_mut(&name) {
            if target.removed && !removed {
                continue;
            }
            if target.broken && target.removed == removed && target.glass != source.glass {
                return Err(invalid());
            }
            target.glass = source.glass;
            target.hints = source.hints;
            target.wall = source.wall;
            target.broken = true;
            target.removed = removed;
        }
    }
    for (name, face, special) in open_doors {
        if let Some(target) = sprites.get_mut(&name) {
            if target.door != 0 || target.hints.multipart {
                return Err(invalid());
            }
            target.door = face;
            target.hints.leaf_open = true;
            target.hints.special_door |= special;
        }
    }
    Ok(sprites)
}

/// A source cell address in 256-tile units.
type Origin = [u8; 2];
/// X, Y, signed Z byte, object index and local compartment.
type Address = [u8; 7];

/// Independent families sharing the same object index space.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Family {
    /// One primary or freezer compartment.
    Storage,
    /// An address-only trough without server inventory.
    Trough,
    /// A discrete door leaf.
    Door,
    /// A multipart gate or garage panel, in its initial role.
    Panel,
    /// A glass pane, including a permanent facade.
    Window,
}

/// A candidate already shipped in one address file.
#[derive(Clone, Copy)]
struct Entry {
    /// Family to compare against the raw declaration.
    family: Family,
    /// A family-specific orientation and initial-state check byte.
    edge: u8,
}

/// Static movement claims awaiting independent evidence from the source map.
#[derive(Default)]
struct Sweeps {
    /// Number of four-member groups in the compact proof.
    roots: usize,
    /// Source cells and chunk numbers that intersect a claimed sweep.
    chunks: HashSet<(Origin, usize)>,
    /// Expected member and profile per square, member zero for inward floors.
    pending: HashMap<[u8; 5], (u8, u8)>,
    /// Destinations whose indoor flags need comparison with room rectangles.
    rooms: HashMap<[u8; 5], bool>,
    /// Destinations covered by at least one indoor rectangle in any cell.
    inside: HashSet<[u8; 5]>,
    /// Total rectangle positions inspected, including overlaps.
    area: usize,
}

/// Reconstructs individual targets independently of the door generator.
impl Sweeps {
    /// Expands the complete sorted `data` into distinct absolute map positions.
    ///
    /// # Errors
    ///
    /// Rejects invalid control flags, coordinate overflow and shared sweeps.
    fn load(&mut self, data: &[u8]) -> Result<()> {
        let rows = records::<6>(data)?;
        if rows.is_empty() || rows.len() > 125_000 || !rows.is_sorted() {
            return Err(invalid());
        }
        self.roots = rows.len();
        for &[a, x, b, y, z, flags] in rows {
            if flags > 15 {
                return Err(invalid());
            }
            let north = flags & 1 != 0;
            let u = i32::from(u16::from_be_bytes([a, x]));
            let v = i32::from(u16::from_be_bytes([b, y]));
            for along in 0..4 {
                for depth in 0..2 {
                    let (dx, dy) = if north {
                        (along, depth)
                    } else {
                        (depth, -along)
                    };
                    let [a, x] = u16::try_from(u + dx).map_err(|_| invalid())?.to_be_bytes();
                    let [b, y] = u16::try_from(v + dy).map_err(|_| invalid())?.to_be_bytes();
                    let pos = [a, x, b, y, z];
                    let role = if depth == 0 {
                        u8::try_from(along + 1).map_err(|_| invalid())?
                    } else {
                        0
                    };
                    if self.pending.insert(pos, (role, flags)).is_some() {
                        return Err(invalid());
                    }
                    self.chunks
                        .insert(([a, b], usize::from(x / 8) * 32 + usize::from(y / 8)));
                    if depth == 1 && (along == 0 || along == 3) {
                        let bit = if along == 0 { 4 } else { 8 };
                        self.rooms.insert(pos, flags & bit != 0);
                    }
                }
            }
        }
        Ok(())
    }

    /// Checks room rectangles in the remainder of `header` at `origin`.
    ///
    /// # Errors
    ///
    /// Rejects malformed or excessive rectangles and out-of-map coordinates.
    fn rooms(&mut self, header: &mut Input<'_>, origin: Origin) -> Result<()> {
        if self.rooms.is_empty() {
            return Ok(());
        }
        let [a, b] = origin.map(|c| i32::from(c) * 256);
        for _ in 0..header.count(65_536)? {
            let inside = !header.line()?.eq_ignore_ascii_case("emptyoutside");
            let z = i8::try_from(header.int()?)
                .map_err(|_| invalid())?
                .to_be_bytes()[0];
            for _ in 0..header.count(65_536)? {
                let x = a.checked_add(header.int()?).ok_or_else(invalid)?;
                let y = b.checked_add(header.int()?).ok_or_else(invalid)?;
                let w = header.count(78 * 256)?;
                let h = header.count(63 * 256)?;
                self.area += w * h;
                if self.area > 16_777_216 {
                    return Err(invalid());
                }
                if !inside {
                    continue;
                }
                let x = usize::try_from(x).map_err(|_| invalid())?;
                let y = usize::try_from(y).map_err(|_| invalid())?;
                for u in x..x + w {
                    let [a, x] = u16::try_from(u).map_err(|_| invalid())?.to_be_bytes();
                    for v in y..y + h {
                        let [b, y] = u16::try_from(v).map_err(|_| invalid())?.to_be_bytes();
                        let key = [a, x, b, y, z];
                        if self.rooms.contains_key(&key) {
                            self.inside.insert(key);
                        }
                    }
                }
            }
            let n = header.count(65_536)?;
            header.take(n * 12)?;
        }
        Ok(())
    }

    /// Checks actual objects on a claimed `square` against its `layers` and `ranks`.
    ///
    /// # Errors
    ///
    /// Rejects an obstacle, a wrong profile or an extra or absent object.
    fn inspect(&mut self, square: [u8; 5], layers: &[Sprite], ranks: &[u8]) -> Result<()> {
        let Some((role, flags)) = self.pending.remove(&square) else {
            return Ok(());
        };
        let mut found = 0;
        for (s, &rank) in layers.iter().zip(ranks) {
            let t = s.hints;
            if !s.known
                || t.solid
                || t.solid_trans
                || s.tree
                || t.special_surface
                || t.walls & !s.door != 0
                || t.door_forced
                || t.frame != 0
                || s.glass != 0
            {
                return Err(invalid());
            }
            match rank {
                0 if t.floor && t.diamond && s.door == 0 => found |= 1,
                1 if role != 0
                    && s.segment == role
                    && s.door == 1 + (flags & 1)
                    && s.fence == (flags & 2 != 0) =>
                {
                    found |= 2
                }
                ATTACHED if t.decoration || (t.floor && t.diamond) => (),
                _ => return Err(invalid()),
            }
        }
        if found != if role == 0 { 1 } else { 3 } {
            return Err(invalid());
        }
        Ok(())
    }

    /// Checks that every claimed stack and destination was accounted for.
    fn complete(&self) -> bool {
        self.pending.is_empty()
            && self
                .rooms
                .iter()
                .all(|(pos, expected)| self.inside.contains(pos) == *expected)
    }
}

/// Decoded addresses retained until matched once to a source layer.
#[derive(Default)]
struct Index {
    /// Compact proofs for the two-way movement of double doors.
    sweeps: Sweeps,
    /// Records still awaiting a matching declaration.
    entries: HashMap<Address, Entry>,
    /// Two bytes of recorded displacement or a diagnostic sentinel.
    links: HashMap<Address, [u8; 2]>,
    /// Static furniture and container sites for detecting shared ground tiles.
    occupied: HashSet<[u8; 5]>,
    /// Supported addresses with an exact control direction.
    door_controls: usize,
    /// Extra ordinary, room-checked gate and climbable control counts.
    additional: [usize; 3],
    /// Indexed window control markers, independent of room access.
    window_controls: usize,
    /// Operable, unobstructed indoor pane sides, counted once per host.
    interior_windows: usize,
    /// Ordinary doors with at least one indoor endpoint.
    interior_doors: usize,
    /// Window endpoints also named as storage or furniture sites.
    shared: usize,
    /// The inclusive all-floor door index is present.
    all_doors: bool,
    /// The supplemental all-floor window index is present.
    all_panes: bool,
    /// Ordinary indexed compartments intentionally lacking a loot profile.
    unstocked: u32,
}

/// Returns complete fixed-length records borrowed from `data`.
///
/// # Errors
///
/// Rejects incomplete records or a zero width.
fn records<const N: usize>(data: &[u8]) -> Result<&[[u8; N]]> {
    if N == 0 || !data.len().is_multiple_of(N) {
        return Err(invalid());
    }
    Ok(data.as_chunks::<N>().0)
}

/// Reads a packed two-bit field by `ordinal` from `bytes`.
///
/// # Errors
///
/// Rejects missing or reserved values.
fn control(bytes: &[u8], ordinal: usize) -> Result<u8> {
    let flags = bits(bytes, ordinal)?;
    if flags == 3 {
        return Err(invalid());
    }
    Ok(flags)
}

/// Returns the low-pair-first two-bit field at `ordinal` in `bytes`.
///
/// # Errors
///
/// Reports an out-of-range field.
fn bits(bytes: &[u8], ordinal: usize) -> Result<u8> {
    Ok(bytes.get(ordinal / 4).ok_or_else(invalid)? >> (2 * (ordinal % 4)) & 3)
}

/// Interprets the compact address files independently of the server.
impl Index {
    /// Registers `key` in its `family` with expected `edge`.
    ///
    /// # Errors
    ///
    /// Rejects duplicate or excessive keys.
    fn insert(&mut self, key: Address, family: Family, edge: u8) -> Result<()> {
        if self.entries.len() >= 2_000_000
            || self.entries.insert(key, Entry { family, edge }).is_some()
        {
            return Err(invalid());
        }
        Ok(())
    }

    /// Reads the indexed controls and physical addresses from `dir`.
    ///
    /// # Errors
    ///
    /// Rejects bad lengths, conflicting addresses, invalid faces or missing files.
    fn load(dir: &Path) -> Result<Self> {
        let mut index = Self::default();
        if dir.join("double-controls.bin").try_exists()? {
            index
                .sweeps
                .load(&read(&dir.join("double-controls.bin"))?)?;
        }
        let storage = read(&dir.join("storage.bin"))?;
        for &[a, x, b, y, z, obj, slot, _, _] in records(&storage)? {
            index.insert([a, x, b, y, z, obj, slot], Family::Storage, 0)?;
            index.occupied.insert([a, x, b, y, z]);
        }
        if dir.join("troughs.bin").try_exists()? {
            for &[a, x, b, y, z, obj, dx, dy] in records(&read(&dir.join("troughs.bin"))?)? {
                let key = [a, x, b, y, z, obj, 0];
                index.insert(key, Family::Trough, 0)?;
                index.links.insert(key, [dx, dy]);
            }
        }
        if dir.join("unstocked.bin").try_exists()? {
            let bits = read(&dir.join("unstocked.bin"))?;
            if bits.len() != (storage.len() / 9).div_ceil(8) {
                return Err(invalid());
            }
            index.unstocked = bits.iter().map(|b| b.count_ones()).sum();
        }
        let mut furniture = HashSet::new();
        for &[a, x, b, y, z, _] in records(&read(&dir.join("cartons.bin"))?)? {
            index.occupied.insert([a, x, b, y, z]);
            furniture.insert([a, x, b, y, z]);
        }
        let doors = read(&dir.join("doors.bin"))?;
        let controls = read(&dir.join("door-controls.bin"))?;
        let rows = records::<4>(&doors)?;
        if controls.len() != rows.len().div_ceil(4) {
            return Err(invalid());
        }
        for (i, &[a, x, b, y]) in rows.iter().enumerate() {
            let edge = control(&controls, i)?;
            index.door_controls += usize::from(edge != 0);
            index.insert([a & 127, x, b, y, 0, 2 + (a >> 7), 0], Family::Door, edge)?;
        }
        index.all_doors = dir.join("map-doors.bin").try_exists()?;
        if index.all_doors {
            let mut legacy = rows.len();
            let mut seen = HashSet::new();
            index.door_controls = 0;
            for &[a, x, b, y, z, obj, flags] in records(&read(&dir.join("map-doors.bin"))?)? {
                let edge = flags & 3;
                let key = [a, x, b, y, z, obj, 0];
                if !matches!(edge, 1 | 2) || !seen.insert([a, x, b, y, z]) {
                    return Err(invalid());
                }
                if let Some(old) = index.entries.remove(&key) {
                    let control = if flags & 16 != 0 { edge } else { 0 };
                    if old.family != Family::Door || old.edge != control {
                        return Err(invalid());
                    }
                    legacy = legacy.checked_sub(1).ok_or_else(invalid)?;
                }
                let extra = flags >> 6;
                if extra != 0 {
                    if flags & 16 != 0 || (extra != 3 && flags & 44 == 0) {
                        return Err(invalid());
                    }
                    *index
                        .additional
                        .get_mut(usize::from(extra - 1))
                        .ok_or_else(invalid)? += 1;
                }
                index.insert(key, Family::Door, edge | (flags & 224))?;
                index.door_controls += usize::from(flags & 16 != 0);
                index.interior_doors += usize::from(flags & 16 != 0 && flags & 12 != 0);
            }
            if legacy != 0 {
                return Err(invalid());
            }
        }
        if dir.join("door-panels.bin").try_exists()? {
            for &[a, x, b, y, z, obj, flags] in records(&read(&dir.join("door-panels.bin"))?)? {
                if obj > 127 || !(1..=14).contains(&(flags >> 4)) {
                    return Err(invalid());
                }
                index.insert([a, x, b, y, z, obj, 0], Family::Panel, flags & !12)?;
            }
        }
        let controls = read(&dir.join("window-controls.bin"))?;
        let interiors = read(&dir.join("window-interiors.bin"))?;
        let mut number = 0;
        for file in ["windows.bin", "pane-sides.bin", "facade-panes.bin"] {
            for &[a, x, b, y, flags] in records(&read(&dir.join(file))?)? {
                let obj = match file {
                    "facade-panes.bin" => {
                        index.window_controls += usize::from(flags & 4 != 0);
                        index.interior_windows += usize::from(flags & 4 != 0 && flags & 48 != 0);
                        if flags & 4 != 0 { 3 } else { 1 }
                    }
                    _ => {
                        index.window_controls += usize::from(control(&controls, number)? != 0);
                        let clear = if file == "windows.bin" {
                            if flags & 4 == 0 { 3 } else { 1 }
                        } else {
                            !(flags >> 2) & 3
                        };
                        index.interior_windows +=
                            usize::from(bits(&interiors, number)? & clear != 0);
                        number += 1;
                        2 + u8::from(file == "pane-sides.bin" && flags & 16 != 0)
                    }
                };
                index.pane([a, x, b, y, 0], obj, flags & 3)?;
            }
        }
        if controls.len() != number.div_ceil(4) || interiors.len() != controls.len() {
            return Err(invalid());
        }
        index.all_panes = dir.join("window-floors.bin").try_exists()?;
        if index.all_panes {
            for &[a, x, b, y, z, obj, flags, metadata] in
                records(&read(&dir.join("window-floors.bin"))?)?
            {
                let state = metadata >> 2;
                if obj > 126 || state > 6 || (!matches!(state, 0 | 5) && flags & !3 != 0) {
                    return Err(invalid());
                }
                let damage = if matches!(state, 1 | 2) { state } else { 0 };
                let host = [a, x, b, y, z];
                let other = index.pane(host, obj, (flags & 3) | (damage << 2))?;
                if matches!(state, 0 | 5)
                    && (furniture.contains(&host)
                        || (state == 5) != furniture.contains(&other)
                        || (state == 5 && flags & 8 == 0))
                {
                    return Err(invalid());
                }
                index.window_controls += usize::from(flags & 64 != 0);
                index.interior_windows +=
                    usize::from(flags & 64 != 0 && (flags >> 2) & (flags >> 4) & 3 != 0);
            }
        }
        Ok(index)
    }

    /// Registers a pane on `host` with its exact `object` and `edge`.
    ///
    /// Returns the opposite square for a separate landing check.
    ///
    /// # Errors
    ///
    /// Rejects invalid faces, out-of-bounds endpoints or duplicate records.
    fn pane(&mut self, host: [u8; 5], object: u8, edge: u8) -> Result<[u8; 5]> {
        let [a, x, b, y, z] = host;
        let mut u = u16::from_be_bytes([a, x]);
        let mut v = u16::from_be_bytes([b, y]);
        match edge & 3 {
            1 => u = u.checked_sub(1).ok_or_else(invalid)?,
            2 => v = v.checked_sub(1).ok_or_else(invalid)?,
            _ => return Err(invalid()),
        }
        let [p, q] = u.to_be_bytes();
        let [r, s] = v.to_be_bytes();
        self.shared +=
            usize::from(self.occupied.contains(&host) || self.occupied.contains(&[p, q, r, s, z]));
        self.insert([a, x, b, y, z, object, 0], Family::Window, edge)?;
        Ok([p, q, r, s, z])
    }
}

/// Number of physical declarations and matched index records.
#[derive(Clone, Copy, Default)]
struct Count {
    /// One unit per declared compartment, door leaf or pane.
    total: u64,
    /// Exact address and family matches.
    matched: u64,
}

/// All counters belonging to a single source cell and floor, or their sum.
#[derive(Clone, Copy, Default)]
struct Level {
    /// Number of source cell floors represented, including entirely empty floors.
    floors: u64,
    /// Nonempty tile positions.
    populated: u64,
    /// Total number of placed tile ordinals.
    layers: u64,
    /// Positions in layer streams with no known definition.
    missing: u64,
    /// Suppressed plant pseudo-containers.
    crops: u64,
    /// Direct primary and freezer slots.
    storage: Count,
    /// Passive troughs included in the storage denominator only.
    troughs: Count,
    /// Leaf placements.
    doors: Count,
    /// Pane placements.
    windows: Count,
}

/// Reporting for one or more cell floors.
impl Level {
    /// Adds the complete `other` row.
    fn add(&mut self, other: Self) {
        self.floors += other.floors;
        self.populated += other.populated;
        self.layers += other.layers;
        self.missing += other.missing;
        self.crops += other.crops;
        for (sum, part) in [
            (&mut self.storage, other.storage),
            (&mut self.troughs, other.troughs),
            (&mut self.doors, other.doors),
            (&mut self.windows, other.windows),
        ] {
            sum.total += part.total;
            sum.matched += part.matched;
        }
    }

    /// Appends counters to `out` after the row identifier.
    ///
    /// # Errors
    ///
    /// Propagates output failures.
    fn write(self, out: &mut impl Write) -> Result<()> {
        writeln!(
            out,
            "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.floors,
            self.populated,
            self.layers,
            self.missing,
            self.crops,
            self.storage.total,
            self.storage.matched,
            self.doors.total,
            self.doors.matched,
            self.windows.total,
            self.windows.matched,
            self.troughs.total,
            self.troughs.matched,
            self.storage.matched + self.troughs.matched
        )
    }
}

/// Aggregation kept independent of walking order.
#[derive(Default)]
struct Audit {
    /// Physical addresses read before visiting any source records.
    index: Index,
    /// All raw trough placements used to verify links across cell boundaries.
    troughs: HashMap<Address, Trough>,
    /// First observed reason per missing declaration.
    reasons: BTreeMap<&'static str, u64>,
    /// Anonymous primary slot counters keyed by transient type ordinal.
    types: BTreeMap<usize, Count>,
    /// Alternate glass placements resolved by a smashed or removed offset.
    alternate: u64,
    /// Physical declarations sharing a square with another family.
    mixed: u64,
    /// Disjoint populations of leaf declarations, each counted once.
    leaves: BTreeMap<&'static str, Count>,
    /// Alternate open sprites in those populations.
    open: Count,
}

/// A candidate stack's independent structural hints.
#[derive(Default)]
struct Stack {
    /// At least one layer lacked a definition.
    unknown: bool,
    /// No ordinary floor or a later full replacement.
    floor: bool,
    /// At least one script or custom constructor.
    scripted: bool,
    /// Requires a stack replacement.
    stacked: bool,
    /// An overlay has no compatible earlier wall.
    unanchored: bool,
    /// Presence of floor, wall or countertop decoration.
    decor: bool,
    /// At least one other obstructing layer.
    blocked: bool,
    /// Additional special features excluded from static storage.
    special: bool,
    /// Number of declared door leaves.
    doors: usize,
    /// Number of declared panes.
    panes: usize,
    /// Number of declared storage slots.
    slots: usize,
    /// Union of door-wall directions.
    door_wall: u8,
    /// Union of window-frame directions.
    frame: u8,
}

/// Independent placement hints used to bucket unmatched source layers.
impl Stack {
    /// Inspects all `layers` once without deciding whether a declaration counts.
    fn examine(layers: &[Sprite]) -> Self {
        let mut stack = Self::default();
        let mut walls = 0;
        for (i, s) in layers.iter().enumerate() {
            let t = s.hints;
            stack.unknown |= !s.known;
            stack.floor |= !t.decoration && t.floor != (i == 0);
            stack.scripted |= s.scripted;
            stack.stacked |= s.stack;
            stack.unanchored |=
                t.overlay && !t.switch && (walls == 0 || t.attachment & walls != t.attachment);
            stack.decor |= t.overlay || t.decoration || t.countertop;
            stack.blocked |= t.blocks_glass || t.special_surface;
            stack.special |= t.skip || t.frame != 0;
            stack.doors += usize::from(s.door != 0);
            stack.panes += usize::from(s.glass != 0);
            stack.slots += usize::from(s.primary.is_some() && !s.crop) + usize::from(s.freezer);
            stack.door_wall |= t.door_wall;
            stack.frame |= t.frame;
            walls |= t.walls;
        }
        stack
    }

    /// Assigns the first diagnostic for an unindexed storage declaration.
    fn storage_reason(&self, unsupported: bool) -> &'static str {
        match () {
            _ if unsupported => "storage.unsupported_profile",
            _ if self.unknown => "storage.unknown_layer",
            _ if self.floor => "storage.floor",
            _ if self.stacked => "storage.stack",
            _ if self.panes != 0 || self.doors != 0 => "storage.opening",
            _ if self.scripted => "storage.special_constructor",
            _ if self.unanchored => "storage.unresolved_overlay",
            _ if self.special => "storage.special_layer",
            _ if self.decor => "storage.decoration",
            _ => "storage.other",
        }
    }

    /// Classifies an unindexed `leaf`, including a `ground_only` limitation.
    fn door_reason(&self, leaf: Sprite, ground_only: bool) -> &'static str {
        let t = leaf.hints;
        match () {
            _ if ground_only => "door.non_ground",
            _ if t.multipart => "door.multipart",
            _ if leaf.hints.leaf_open => "door.open_variant",
            _ if self.unknown => "door.unknown_layer",
            _ if self.doors > 1 || self.panes > 0 => "door.other_opening",
            _ if self.floor => "door.floor",
            _ if self.scripted => "door.special_constructor",
            _ if self.unanchored => "door.unresolved_overlay",
            _ if !(t.named_door && t.door_material && t.door_sound) => "door.special_type",
            _ if self.door_wall != leaf.door || t.attachment != leaf.door => {
                "door.wall_or_attachment"
            }
            _ if self.blocked => "door.obstruction_or_surface",
            _ if self.slots > 0 => "door.storage",
            _ => "door.additional_layers",
        }
    }

    /// Classifies a missing `pane` using `ground_only`, cell `seam` and `ordinal`.
    fn pane_reason(
        &self,
        pane: Sprite,
        ground_only: bool,
        seam: bool,
        ordinal: u8,
    ) -> &'static str {
        let t = pane.hints;
        match () {
            _ if ground_only => "window.non_ground",
            _ if pane.broken => "window.damaged_sprite",
            _ if !t.smashable || (!t.closed && !t.full_window) => "window.state_or_offset",
            _ if self.unknown => "window.unknown_layer",
            _ if self.floor => "window.floor",
            _ if self.panes > 1 || self.doors > 0 => "window.other_opening",
            _ if seam => "window.cell_edge",
            _ if self.frame & pane.glass != pane.glass => "window.frame",
            _ if self.slots > 0 => "window.storage",
            _ if self.blocked => "window.obstruction_or_surface",
            _ if !matches!(ordinal, 1..=3) => "window.long_prefix",
            _ if t.full_window => "window.commercial_stack",
            _ => "window.stack_or_landing",
        }
    }
}

/// Missing layer sentinel outside the signed object index domain.
const ATTACHED: u8 = u8::MAX;

/// Determines final per-layer object ranks in this independent audit.
///
/// A rank is shifted only when a later insertion or removal affects it.
/// This allows address comparison without consulting any discovery profile.
///
/// # Errors
///
/// Rejects overlong or internally inconsistent stacks in `layers`.
fn projection(layers: &[Sprite]) -> Result<[u8; 255]> {
    if layers.len() > 255 {
        return Err(invalid());
    }
    let mut ranks = [ATTACHED; 255];
    let mut size = 0u8;
    let mut floor = None;
    let mut tree = None;
    let mut attachments = 0;
    let mut frame_walls = 0;
    let mut counter = false;
    for (i, s) in layers.iter().enumerate() {
        let t = s.hints;
        if !s.known {
            continue;
        }
        let mut replaced = None;
        if t.floor
            && t.diamond
            && !t.transparent_floor
            && let Some(base) = floor
        {
            let previous: &Sprite = layers.get(base).ok_or_else(invalid)?;
            if previous.hints.diamond {
                let prior = std::mem::replace(ranks.get_mut(base).ok_or_else(invalid)?, ATTACHED);
                if !previous.entity {
                    *ranks.get_mut(i).ok_or_else(invalid)? = prior;
                    floor = Some(i);
                    continue;
                }
                replaced = Some(prior);
                floor = None;
            }
        }
        let independent = s.object || s.door != 0 || s.glass != 0;
        if !independent {
            if t.frame != 0 {
                if t.frame & frame_walls != 0 {
                    continue;
                }
            } else if t.countertop {
                if counter {
                    continue;
                }
            } else if t.overlay {
                let candidates = if t.attached_se {
                    4
                } else if t.attachment & 1 != 0 {
                    1
                } else if t.attachment & 2 != 0 {
                    2
                } else {
                    8
                };
                if attachments & candidates != 0 {
                    continue;
                }
            } else if t.decoration {
                continue;
            }
        }
        if s.tree {
            if s.planted && !floor.and_then(|n| layers.get(n)).is_some_and(|p| p.natural) {
                continue;
            }
            if let Some(old) = tree.replace(i) {
                replaced = Some(std::mem::replace(
                    ranks.get_mut(old).ok_or_else(invalid)?,
                    ATTACHED,
                ));
            }
        }
        let before = ranks.get_mut(..i).ok_or_else(invalid)?;
        if let Some(old) = replaced {
            size = size.checked_sub(1).ok_or_else(invalid)?;
            for rank in before.iter_mut() {
                if *rank != ATTACHED && *rank > old {
                    *rank -= 1;
                }
            }
        }
        let cut = t.walls | t.glass_wall | t.frame;
        let priority = cut != 0 || t.ordered_wall || t.door_frame != 0 || t.southeast;
        let mut next = size;
        if s.door == 0 && priority {
            for (p, &rank) in layers.iter().zip(before.iter()) {
                if p.door != 0 && rank != ATTACHED {
                    next = rank;
                }
            }
            for rank in before.iter_mut() {
                if *rank != ATTACHED && *rank >= next {
                    *rank = rank.checked_add(1).ok_or_else(invalid)?;
                }
            }
        }
        *ranks.get_mut(i).ok_or_else(invalid)? = next;
        size = size.checked_add(1).ok_or_else(invalid)?;
        if t.floor {
            floor.get_or_insert(i);
        }
        if cut != 0 || t.southeast {
            attachments |= 8;
        }
        if t.southeast {
            attachments |= 4;
        } else {
            attachments |= cut;
        }
        if s.segment >= 9 {
            attachments |= s.door;
        }
        attachments |= s.glass;
        if s.wall && s.door == 0 {
            frame_walls |= cut | u8::from(t.southeast);
        }
        counter |= t.anchor;
    }
    Ok(ranks)
}

/// Compares declarations with the current product indices.
impl Audit {
    /// Verifies expected grid destinations once all cells have been visited.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent diagnostic markers, missing rows and bad offsets.
    fn check_troughs(&self) -> Result<()> {
        let mut masters = HashMap::new();
        for (&[a, x, b, y, z, ..], t) in &self.troughs {
            if t.delta == [0, 0]
                && let Some(id) = t.group
            {
                masters
                    .entry([
                        u16::from_be_bytes([a, x]),
                        u16::from_be_bytes([b, y]),
                        u16::from(z),
                    ])
                    .and_modify(|v| *v = None)
                    .or_insert(Some(id));
            }
        }
        for (key, &bytes) in &self.index.links {
            let t = self.troughs.get(key).ok_or_else(invalid)?;
            let &[a, x, b, y, z, ..] = key;
            let expected = match t.group {
                None => [254; 2],
                Some(_) if t.delta == [0, 0] => [0; 2],
                Some(id) => {
                    let dest = [
                        u16::from_be_bytes([a, x])
                            .checked_add(u16::from(t.delta[0]))
                            .ok_or_else(invalid)?,
                        u16::from_be_bytes([b, y])
                            .checked_add(u16::from(t.delta[1]))
                            .ok_or_else(invalid)?,
                        u16::from(z),
                    ];
                    if masters.get(&dest) == Some(&Some(id)) {
                        t.delta
                    } else {
                        [255; 2]
                    }
                }
            };
            if bytes != expected {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "trough role or grid offset mismatch",
                ));
            }
        }
        Ok(())
    }

    /// Counts a single `family` at `key` using face `edge` when available.
    ///
    /// Returns whether the address matched. A miss increments `reason`.
    fn account(
        &mut self,
        count: &mut Count,
        key: Address,
        family: Family,
        edge: u8,
        reason: &'static str,
    ) -> bool {
        count.total += 1;
        if self
            .index
            .entries
            .get(&key)
            .is_some_and(|e| e.family == family && (e.edge == 0 || e.edge == edge))
        {
            self.index.entries.remove(&key);
            count.matched += 1;
            true
        } else {
            *self.reasons.entry(reason).or_default() += 1;
            false
        }
    }

    /// Inspects the declared `layers` on a populated `tile` and updates `level`.
    ///
    /// No discovery predicate decides how many candidate objects to count.
    /// The ordinal projection handles attachments used by the retained indices.
    ///
    /// # Errors
    ///
    /// Rejects a stack whose ordinary object ordinals exceed the byte range.
    fn site(&mut self, tile: [u8; 5], layers: &[Sprite], level: &mut Level) -> Result<()> {
        let [a, x, b, y, z] = tile;
        let stack = Stack::examine(layers);
        if (stack.panes > 0 && stack.doors > 0)
            || (stack.slots > 0 && stack.panes + stack.doors > 0)
        {
            self.mixed += 1;
        }
        let ranks = projection(layers)?;
        self.index.sweeps.inspect(tile, layers, &ranks)?;
        for (i, &s) in layers.iter().enumerate() {
            let t = s.hints;
            let ordinal = *ranks.get(i).ok_or_else(invalid)?;
            let key = [a, x, b, y, z, ordinal, 0];
            if s.door != 0 {
                let (class, check) = if s.segment == 0 {
                    let mut expected = s.door | (u8::from(t.leaf_open) << 5);
                    if self.index.entries.get(&key).is_some_and(|e| e.edge >= 64)
                        && !t.door_forced
                        && !layers.iter().zip(&ranks).any(|(part, &rank)| {
                            rank != ATTACHED
                                && (part.hints.solid || part.hints.solid_trans || part.tree)
                        })
                    {
                        expected |= match (s.fence, t.door_hoppable) {
                            (false, false) => 64,
                            (true, false) => 128,
                            (true, true) => 192,
                            (false, true) => 0,
                        };
                    }
                    (Family::Door, expected)
                } else {
                    (
                        Family::Panel,
                        (s.segment << 4) | (u8::from(s.side) << 1) | (s.door - 1),
                    )
                };
                let matched = self.account(
                    &mut level.doors,
                    key,
                    class,
                    check,
                    stack.door_reason(s, z != 0 && !self.index.all_doors),
                );
                let family = if s.segment != 0 {
                    if s.segment > 8 { "garage" } else { "double" }
                } else if t.special_door {
                    "single_special"
                } else {
                    "single_ordinary"
                };
                let value = self.leaves.entry(family).or_default();
                value.total += 1;
                value.matched += u64::from(matched);
                if t.leaf_open && s.segment == 0 {
                    self.open.total += 1;
                    self.open.matched += u64::from(matched);
                }
            }
            if s.glass != 0 {
                self.alternate += u64::from(s.broken);
                let seam = (x == 0 && s.glass == 1) || (y == 0 && s.glass == 2);
                self.account(
                    &mut level.windows,
                    key,
                    Family::Window,
                    s.glass
                        | if s.removed {
                            8
                        } else if s.broken {
                            4
                        } else {
                            0
                        },
                    stack.pane_reason(s, z != 0 && !self.index.all_panes, seam, ordinal),
                );
            }
            if s.crop {
                level.crops += 1;
            } else {
                if let Some(kind) = s.primary {
                    let matched = if let Some(t) = s.trough {
                        if self.troughs.insert(key, t).is_some() {
                            return Err(invalid());
                        }
                        level.storage.total += 1;
                        self.account(
                            &mut level.troughs,
                            key,
                            Family::Trough,
                            0,
                            "storage.passive_trough",
                        )
                    } else {
                        self.account(
                            &mut level.storage,
                            key,
                            Family::Storage,
                            0,
                            stack.storage_reason(
                                t.profile == 0 && (!t.unstocked || self.index.unstocked == 0),
                            ),
                        )
                    };
                    let value = self.types.entry(kind).or_default();
                    value.total += 1;
                    value.matched += u64::from(matched);
                }
                if s.freezer {
                    let cold = [a, x, b, y, z, ordinal, u8::from(s.primary.is_some())];
                    self.account(
                        &mut level.storage,
                        cold,
                        Family::Storage,
                        0,
                        stack.storage_reason(false),
                    );
                }
            }
        }
        Ok(())
    }
}

/// Checks that all headers and packs in `map` match the optional coverage `bitmap`.
///
/// # Errors
///
/// Rejects a missing pair, a duplicate, an unsupported map or an unexpected bit.
pub(super) fn origins(map: &Path, bitmap: Option<&[u8]>) -> Result<Vec<Origin>> {
    let info = read(&map.join("map.info"))?;
    if !std::str::from_utf8(&info)
        .map_err(|_| invalid())?
        .lines()
        .any(|s| s.trim() == "fixed2x=true")
    {
        return Err(invalid());
    }
    let mut headers = HashSet::new();
    let mut packs = HashSet::new();
    for file in fs::read_dir(map)? {
        let path = file?.path();
        let (set, prefix) = match path.extension().and_then(|s| s.to_str()) {
            Some("lotheader") => (&mut headers, ""),
            Some("lotpack") => (&mut packs, "world_"),
            _ => continue,
        };
        let (x, y) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix(prefix))
            .and_then(|s| s.split_once('_'))
            .ok_or_else(invalid)?;
        let origin = [
            x.parse::<u8>().map_err(|_| invalid())?,
            y.parse::<u8>().map_err(|_| invalid())?,
        ];
        if origin[0] >= 78 || origin[1] >= 63 || !set.insert(origin) {
            return Err(invalid());
        }
    }
    if headers != packs || headers.len() != 4065 || bitmap.is_some_and(|b| b.len() != 630) {
        return Err(invalid());
    }
    for (offset, byte) in bitmap.unwrap_or_default().iter().enumerate() {
        for bit in 0..8 {
            let x = u8::try_from((offset % 10) * 8 + bit).map_err(|_| invalid())?;
            let y = u8::try_from(offset / 10).map_err(|_| invalid())?;
            if (byte & (1 << bit) != 0) != headers.contains(&[x, y]) {
                return Err(invalid());
            }
        }
    }
    let mut cells = headers.into_iter().collect::<Vec<_>>();
    cells.sort_unstable();
    Ok(cells)
}

/// Reads the dictionary and inclusive floor range of one `header`.
///
/// Each stream in `pack` is read in its own directory-bounded slice. The
/// returned rows cover every declared level at the source cell `origin`.
/// Populated positions and known placements contribute to `audit`.
///
/// # Errors
///
/// Rejects corrupt metadata, impossible offsets, malformed square runs,
/// references beyond `sprites`' local binding or extra chunk data.
fn inspect(
    audit: &mut Audit,
    sprites: &Dictionary,
    origin: Origin,
    header: &[u8],
    pack: &[u8],
) -> Result<(i32, Vec<Level>)> {
    let mut h = Input(header);
    h.header(b"LOTH")?;
    let mut dictionary = Vec::new();
    for _ in 0..h.count(65536)? {
        dictionary.push(sprites.get(h.line()?).copied().unwrap_or_default());
    }
    if h.int()? != 8 || h.int()? != 8 {
        return Err(invalid());
    }
    let (low, high) = (h.int()?, h.int()?);
    audit.index.sweeps.rooms(&mut h, origin)?;
    if low < -32 || high > 31 || low > high {
        return Err(invalid());
    }
    let mut levels = vec![
        Level {
            floors: 1,
            ..Level::default()
        };
        usize::try_from(high - low + 1).map_err(|_| invalid())?
    ];
    let mut dir = Input(pack);
    dir.header(b"LOTP")?;
    if dir.int()? != 1024 {
        return Err(invalid());
    }
    let mut offsets = Vec::with_capacity(1025);
    for _ in 0..1024 {
        offsets.push(dir.count(pack.len())?);
        if dir.int()? != 0 {
            return Err(invalid());
        }
    }
    if offsets.first().copied() != Some(pack.len() - dir.0.len()) {
        return Err(invalid());
    }
    offsets.push(pack.len());
    let mut layers = Vec::new();
    let limit = 64 * levels.len();
    let [a, b] = origin;
    for (chunk, range) in offsets.windows(2).enumerate() {
        let &[start, end] = range else {
            return Err(invalid());
        };
        let mut src = Input(pack.get(start..end).ok_or_else(invalid)?);
        let sweep = audit.index.sweeps.chunks.contains(&(origin, chunk));
        let mut pos = 0;
        while pos < limit {
            let length = src.int()?;
            if length == -1 {
                let skip = src.count(limit - pos)?;
                if skip == 0 {
                    return Err(invalid());
                }
                pos += skip;
                continue;
            }
            if !(2..=256).contains(&length) {
                return Err(invalid());
            }
            src.int()?;
            let count = usize::try_from(length - 1).map_err(|_| invalid())?;
            let ordinals = records::<4>(src.take(count * 4)?)?;
            let level = levels.get_mut(pos / 64).ok_or_else(invalid)?;
            level.populated += 1;
            level.layers += u64::try_from(count).map_err(|_| invalid())?;
            let symbol = |raw| -> Result<Sprite> {
                let i = usize::try_from(u32::from_le_bytes(raw)).map_err(|_| invalid())?;
                dictionary.get(i).copied().ok_or_else(invalid)
            };
            let mut interesting = sweep;
            for &raw in ordinals {
                let sprite = symbol(raw)?;
                level.missing += u64::from(!sprite.known);
                interesting |= sprite.primary.is_some()
                    || sprite.freezer
                    || sprite.glass != 0
                    || sprite.door != 0;
            }
            if interesting {
                layers.clear();
                for &raw in ordinals {
                    layers.push(symbol(raw)?);
                }
                let x = u8::try_from(chunk / 32 * 8 + (pos % 64) / 8).map_err(|_| invalid())?;
                let y = u8::try_from(chunk % 32 * 8 + pos % 8).map_err(|_| invalid())?;
                let z = low + i32::try_from(pos / 64).map_err(|_| invalid())?;
                audit.site(
                    [
                        a,
                        x,
                        b,
                        y,
                        i8::try_from(z).map_err(|_| invalid())?.to_be_bytes()[0],
                    ],
                    &layers,
                    level,
                )?;
            }
            pos += 1;
        }
        if !src.0.is_empty() {
            return Err(invalid());
        }
    }
    Ok((low, levels))
}

/// Writes a complete TSV audit from `media` and the existing indices in `data`.
///
/// With `detail`, each source cell floor also gets a row. No imported
/// names, files or per-square positions are exported.
///
/// # Errors
///
/// Rejects malformed or incomplete inputs, duplicate or unmatched
/// index entries and output failures. Ignore partial output on error.
pub(super) fn run(media: &Path, data: &Path, detail: bool) -> Result<()> {
    let map = media.join("maps").join("Muldraugh, KY");
    let cells = origins(&map, Some(&read(&data.join("cells.bin"))?))?;
    let mut types = Vec::new();
    let sprites = dictionary(media, &mut types)?;
    let mut audit = Audit {
        index: Index::load(data)?,
        ..Audit::default()
    };
    let mut totals = BTreeMap::<i32, Level>::new();
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "scope\tcx\tcy\tz\tcell_floors\tpositions\tlayers\tunknown\tcrops\tslots\tindexed_slots\tdoors\tindexed_doors\tpanes\tindexed_panes\ttroughs\tindexed_troughs\trecognized_slots"
    )?;
    for &[x, y] in &cells {
        let (low, levels) = inspect(
            &mut audit,
            &sprites,
            [x, y],
            &read(&map.join(format!("{x}_{y}.lotheader")))?,
            &read(&map.join(format!("world_{x}_{y}.lotpack")))?,
        )
        .map_err(|e| io::Error::new(e.kind(), format!("invalid cell ({x},{y})")))?;
        for (z, level) in (low..).zip(levels) {
            totals.entry(z).or_default().add(level);
            if detail {
                write!(out, "cell\t{x}\t{y}\t{z}")?;
                level.write(&mut out)?;
            }
        }
    }
    audit.check_troughs()?;
    if !audit.index.sweeps.complete() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "incomplete double-door sweep or mismatched room",
        ));
    }
    let mut all = Level::default();
    for (z, level) in totals {
        all.add(level);
        write!(out, "level\t-\t-\t{z}")?;
        level.write(&mut out)?;
    }
    write!(out, "all\t-\t-\t-")?;
    all.write(&mut out)?;
    for (key, n) in [
        ("cells", cells.len()),
        ("chunks", cells.len() * 1024),
        ("door_controls", audit.index.door_controls),
        ("double_controls", audit.index.sweeps.roots),
        ("extra_ordinary", audit.index.additional[0]),
        ("extra_gates", audit.index.additional[1]),
        ("extra_hoppable", audit.index.additional[2]),
        ("interior_doors", audit.index.interior_doors),
        ("window_controls", audit.index.window_controls),
        ("interior_windows", audit.index.interior_windows),
        ("shared_window_sites", audit.index.shared),
        ("unmatched_index_rows", audit.index.entries.len()),
    ] {
        writeln!(out, "metric\t{key}\t{n}")?;
    }
    if !audit.index.entries.is_empty() {
        for family in [
            Family::Door,
            Family::Panel,
            Family::Window,
            Family::Storage,
            Family::Trough,
        ] {
            let count = audit
                .index
                .entries
                .values()
                .filter(|row| row.family == family)
                .count();
            writeln!(out, "unmatched\t{family:?}\t{count}")?;
        }
    }
    writeln!(out, "metric\tdamaged_panes\t{}", audit.alternate)?;
    writeln!(out, "metric\tmixed_family_squares\t{}", audit.mixed)?;
    writeln!(out, "metric\tunstocked\t{}", audit.index.unstocked)?;
    writeln!(
        out,
        "metric\topen_leaves\t{}\t{}",
        audit.open.total, audit.open.matched
    )?;
    for (family, count) in audit.leaves {
        writeln!(out, "leaves\t{family}\t{}\t{}", count.total, count.matched)?;
    }
    for (key, n) in audit.reasons {
        writeln!(out, "miss\t{key}\t{n}")?;
    }
    for (index, count) in audit.types {
        writeln!(
            out,
            "primary_type\t{index}\t{}\t{}",
            count.total, count.matched
        )?;
    }
    out.flush()?;
    if !audit.index.entries.is_empty() {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/map_audit.rs"]
mod tests;
