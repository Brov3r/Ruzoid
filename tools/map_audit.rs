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

/// Raw sprite information retained only during the local audit.
#[derive(Clone, Copy, Default)]
struct Sprite {
    /// Presence in the installed tile definitions.
    known: bool,
    /// Position in the transient container-key dictionary.
    primary: Option<usize>,
    /// Freezer declarations are independent of primary types.
    freezer: bool,
    /// The client omits these plant pseudo-containers.
    crop: bool,
    /// Ordinary or multipart leaf direction, west 1, north 2.
    door: u8,
    /// Glass direction, distinct from an uppercase window frame.
    glass: u8,
    /// Alternate sprite offsets for smashed and removed glass.
    variants: [i32; 2],
    /// Alternate glass variant recognized by the vanilla client loader.
    broken: bool,
    /// Declares a replacement stack.
    stack: bool,
    /// Script handler or custom object construction.
    scripted: bool,
    /// Disambiguating flags used only for the explanation of missed sites.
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
                for _ in 0..src.count(1024)? {
                    let (property, value) = (src.line()?, src.line()?);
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
                    sprites.insert(key, sprite);
                }
            }
        }
        if !src.0.is_empty() {
            return Err(invalid());
        }
    }
    // IsoWorld.registerFakeJumboTree creates this tree outside TDEF.
    sprites.insert(
        "jumbo_tree_01_0".to_owned(),
        Sprite {
            known: true,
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
        for offset in sprite.variants {
            if offset != 0 {
                let n = id.checked_add(offset).ok_or_else(invalid)?;
                variants.push((format!("{sheet}_{n}"), sprite.glass));
            }
        }
    }
    for (name, face) in variants {
        if let Some(target) = sprites.get_mut(&name) {
            target.glass |= face;
            target.broken = true;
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
    /// A discrete door leaf.
    Door,
    /// A glass pane, including a permanent facade.
    Window,
}

/// A candidate already shipped in one address file.
#[derive(Clone, Copy)]
struct Entry {
    /// Family to compare against the raw declaration.
    family: Family,
    /// Zero if unavailable, otherwise west 1 or north 2.
    edge: u8,
}

/// Decoded addresses retained until matched once to a source layer.
#[derive(Default)]
struct Index {
    /// Records still awaiting a matching declaration.
    entries: HashMap<Address, Entry>,
    /// Static furniture and container sites for detecting shared ground tiles.
    occupied: HashSet<[u8; 5]>,
    /// Supported addresses with an exact control direction.
    door_controls: usize,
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
        let storage = read(&dir.join("storage.bin"))?;
        for &[a, x, b, y, z, obj, slot, _, _] in records(&storage)? {
            index.insert([a, x, b, y, z, obj, slot], Family::Storage, 0)?;
            index.occupied.insert([a, x, b, y, z]);
        }
        if dir.join("unstocked.bin").try_exists()? {
            let bits = read(&dir.join("unstocked.bin"))?;
            if bits.len() != (storage.len() / 9).div_ceil(8) {
                return Err(invalid());
            }
            index.unstocked = bits.iter().map(|b| b.count_ones()).sum();
        }
        for &[a, x, b, y, z, _] in records(&read(&dir.join("cartons.bin"))?)? {
            index.occupied.insert([a, x, b, y, z]);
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
                if !matches!(edge, 1 | 2) || flags & 192 != 0 || !seen.insert([a, x, b, y, z]) {
                    return Err(invalid());
                }
                if let Some(old) = index.entries.remove(&key) {
                    let control = if flags & 16 != 0 { edge } else { 0 };
                    if old.family != Family::Door || old.edge != control {
                        return Err(invalid());
                    }
                    legacy = legacy.checked_sub(1).ok_or_else(invalid)?;
                }
                index.insert(key, Family::Door, edge)?;
                index.door_controls += usize::from(flags & 16 != 0);
                index.interior_doors += usize::from(flags & 16 != 0 && flags & 12 != 0);
            }
            if legacy != 0 {
                return Err(invalid());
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
            for &[a, x, b, y, z, obj, flags] in records(&read(&dir.join("window-floors.bin"))?)? {
                index.pane([a, x, b, y, z], obj, flags & 3)?;
                index.window_controls += usize::from(flags & 64 != 0);
                index.interior_windows +=
                    usize::from(flags & 64 != 0 && (flags >> 2) & (flags >> 4) & 3 != 0);
            }
        }
        Ok(index)
    }

    /// Registers a pane on `host` with its exact `object` and `edge`.
    ///
    /// # Errors
    ///
    /// Rejects invalid faces, out-of-bounds endpoints or duplicate records.
    fn pane(&mut self, host: [u8; 5], object: u8, edge: u8) -> Result<()> {
        let [a, x, b, y, z] = host;
        let mut u = u16::from_be_bytes([a, x]);
        let mut v = u16::from_be_bytes([b, y]);
        match edge {
            1 => u = u.checked_sub(1).ok_or_else(invalid)?,
            2 => v = v.checked_sub(1).ok_or_else(invalid)?,
            _ => return Err(invalid()),
        }
        let [p, q] = u.to_be_bytes();
        let [r, s] = v.to_be_bytes();
        self.shared +=
            usize::from(self.occupied.contains(&host) || self.occupied.contains(&[p, q, r, s, z]));
        self.insert([a, x, b, y, z, object, 0], Family::Window, edge)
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
            "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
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
            self.windows.matched
        )
    }
}

/// Aggregation kept independent of walking order.
#[derive(Default)]
struct Audit {
    /// Physical addresses read before visiting any source records.
    index: Index,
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

/// Projects the zero-based object ordinal of a single leaf at `at` in `layers`.
///
/// The count includes objects before the leaf and independently inserted
/// higher-priority walls after it. Attachment presence is inferred from
/// prior physical targets, including the southeast anchor.
///
/// # Errors
///
/// Rejects an ordinal above the physical record width.
fn door_ordinal(layers: &[Sprite], at: usize) -> Result<u8> {
    let mut anchors = 0u8;
    let mut counter = false;
    let mut base = None;
    let mut ord = 0u8;
    for (i, sprite) in layers.iter().enumerate() {
        let part = sprite.hints;
        if i == at {
            continue;
        }
        let attached = if part.switch {
            false
        } else if part.countertop {
            counter
        } else if part.overlay {
            match (part.attached_se, part.attachment) {
                (true, _) => anchors & 4 != 0,
                (false, 0) => anchors != 0,
                (false, face) => anchors & face != 0,
            }
        } else {
            part.decoration
        };
        let replacement =
            part.floor && part.diamond && !part.transparent_floor && base == Some(true);
        if attached || replacement {
            continue;
        }
        if part.floor {
            base.get_or_insert(part.diamond);
        }
        counter |= part.anchor;
        let wall = part.walls | part.glass_wall | part.frame | (u8::from(part.southeast) << 2);
        anchors |= wall;
        if i < at || (sprite.door == 0 && (wall != 0 || part.door_frame != 0 || part.ordered_wall))
        {
            ord = ord.checked_add(1).ok_or_else(invalid)?;
        }
    }
    Ok(ord)
}

/// Compares declarations with the current product indices.
impl Audit {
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
        let mut ordinal = 0u8;
        let mut anchor = false;
        let mut base = None;
        for (i, &s) in layers.iter().enumerate() {
            let t = s.hints;
            let replaced = t.floor && t.diamond && !t.transparent_floor && base == Some(true);
            let attached =
                replaced || t.decoration || (t.overlay && !t.switch) || (t.countertop && anchor);
            if t.floor && !attached {
                base.get_or_insert(t.diamond);
            }
            let key = [a, x, b, y, z, ordinal, 0];
            if s.door != 0 {
                let door = [a, x, b, y, z, door_ordinal(layers, i)?, 0];
                let matched = self.account(
                    &mut level.doors,
                    door,
                    Family::Door,
                    s.door,
                    stack.door_reason(s, z != 0 && !self.index.all_doors),
                );
                let family = if t.multipart {
                    "multipart"
                } else if t.special_door {
                    "single_special"
                } else {
                    "single_ordinary"
                };
                let value = self.leaves.entry(family).or_default();
                value.total += 1;
                value.matched += u64::from(matched);
                if t.leaf_open {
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
                    s.glass,
                    stack.pane_reason(s, z != 0 && !self.index.all_panes, seam, ordinal),
                );
            }
            if s.crop {
                level.crops += 1;
            } else {
                if let Some(kind) = s.primary {
                    let matched = self.account(
                        &mut level.storage,
                        key,
                        Family::Storage,
                        0,
                        stack.storage_reason(
                            t.profile == 0 && (!t.unstocked || self.index.unstocked == 0),
                        ),
                    );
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
            if !attached {
                ordinal = ordinal.checked_add(1).ok_or_else(invalid)?;
                anchor |= t.anchor;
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
            let mut interesting = false;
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
        "scope\tcx\tcy\tz\tcell_floors\tpositions\tlayers\tunknown\tcrops\tslots\tindexed_slots\tdoors\tindexed_doors\tpanes\tindexed_panes"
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
        ("interior_doors", audit.index.interior_doors),
        ("window_controls", audit.index.window_controls),
        ("interior_windows", audit.index.interior_windows),
        ("shared_window_sites", audit.index.shared),
        ("unmatched_index_rows", audit.index.entries.len()),
    ] {
        writeln!(out, "metric\t{key}\t{n}")?;
    }
    if !audit.index.entries.is_empty() {
        for family in [Family::Door, Family::Window, Family::Storage] {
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
