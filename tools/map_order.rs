//! Projection of a LOTP layer stack onto the initial square object list.
//!
//! See `map-order.md` for loader evidence. Eligibility never influences order.

use super::Tile;

/// Extra sprite facts used only when reconstructing the object list.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Facts {
    /// A LOTH name without an entry in the initialized sprite dictionary.
    missing: bool,
    /// Tree whose creation displaces an earlier tree.
    pub(super) tree: bool,
    /// Vegetation trees require a natural ground sprite.
    needs_natural: bool,
    /// Ground sprite in the natural blends family.
    natural: bool,
    /// The resolved type is a wall that can absorb a window frame.
    wall: bool,
    /// A dedicated constructor precedes decoration handling.
    independent: bool,
    /// An entity component can require rebuilding a replaced floor.
    entity: bool,
}

/// Collects loader-specific metadata without changing storage or control policy.
impl Facts {
    /// Identifies an unresolved layer excluded by the sprite dictionary.
    pub(super) fn missing() -> Self {
        Self {
            missing: true,
            ..Self::default()
        }
    }

    /// Constructs the tree registered outside the TDEF sheets.
    pub(super) fn jumbo() -> Self {
        Self {
            tree: true,
            ..Self::default()
        }
    }

    /// Recognizes the two name families used by the loader in `sheet`.
    pub(super) fn sheet(&mut self, sheet: &str) {
        self.natural = sheet.starts_with("blends_natural");
        self.needs_natural = sheet.starts_with("vegetation_trees");
    }

    /// Applies a TDEF `key` and `value` in definition and patch order.
    pub(super) fn observe(&mut self, key: &str, value: &str) {
        match key {
            "tree" => self.tree = true,
            "wall"
            | "WallW"
            | "WallN"
            | "WallNW"
            | "WallNWTrans"
            | "WallWTrans"
            | "WallNTrans"
            | "UnbreakableWindowW"
            | "UnbreakableWindowN"
            | "UnbreakableWindowNW" => self.wall = true,
            "WindowW" | "WindowN" => self.wall = false,
            "EntityScript" | "EntityScriptName" => self.entity = true,
            "radio" | "signal" | "jukebox" => self.independent = true,
            "IsoType" if value == "IsoCombinationWasherDryer" => self.independent = true,
            "container"
                if matches!(
                    value,
                    "clothingwasher" | "clothingdryer" | "toaster" | "coffeemaker"
                ) =>
            {
                self.independent = true
            }
            _ => {}
        }
    }
}

/// Original layer numbers in final object order, with attached layers omitted.
pub(super) struct Order(Vec<usize>);

/// Lookups distinguish an omitted layer from the valid ordinal zero.
impl Order {
    /// Returns the signed-byte-compatible object ordinal of `layer`.
    ///
    /// An out-of-bounds, replaced or attached layer has no independent object.
    pub(super) fn ordinal(&self, layer: usize) -> Option<u8> {
        let index = self.0.iter().position(|&id| id == layer)?;
        u8::try_from(index).ok()
    }
}

/// Returns the effective west/north cut bits of `tile` after sprite loading.
fn cuts(tile: &Tile) -> u8 {
    tile.walls | tile.frame | tile.glass_wall | u8::from(tile.southeast)
}

/// Tests whether `anchor` can hold `overlay` on the requested side.
fn accepts(anchor: &Tile, overlay: &Tile) -> bool {
    if overlay.attached_se {
        return anchor.southeast;
    }
    let direction = match overlay.attachment {
        0 => return cuts(anchor) != 0,
        1 | 3 => 1,
        _ => 2,
    };
    (!anchor.southeast && cuts(anchor) & direction != 0)
        || anchor.pane & direction != 0
        || (anchor.door_panel >= 9 && anchor.door & direction != 0)
}

/// Determines whether `tile` consumes no slot given previously loaded `objects`.
fn attached<'a>(tile: &Tile, mut objects: impl Iterator<Item = &'a Tile>) -> bool {
    if tile.door != 0 || tile.switch || tile.curtain || tile.drape != 0 || tile.pane != 0 {
        return false;
    }
    if tile.frame != 0 {
        return objects.any(|host| host.order.wall && cuts(host) & tile.frame != 0);
    }
    if tile.declaration.is_some() || tile.storage_fire || tile.order.independent {
        return false;
    }
    if tile.countertop {
        return objects.any(|host| host.anchor);
    }
    if tile.overlay {
        return objects.any(|host| accepts(host, tile));
    }
    tile.decoration
}

/// Reconstructs final positions for all `parts` of a square in LOTP order.
///
/// Returns no projection for overlong stacks or an object list that cannot
/// be addressed with nonnegative signed bytes. The buffer only contains
/// indices obtained from enumerating this same immutable slice.
pub(super) fn resolve(parts: &[Tile]) -> Option<Order> {
    if parts.len() > usize::from(u8::MAX) {
        return None;
    }
    let mut ids = Vec::<usize>::with_capacity(parts.len());
    for (layer, tile) in parts.iter().enumerate() {
        if tile.order.missing {
            continue;
        }
        let existing = |id: &usize| parts.get(*id);
        if tile.floor
            && tile.diamond
            && !tile.transparent_floor
            && let Some(slot) = ids
                .iter()
                .position(|id| existing(id).is_some_and(|t| t.floor))
        {
            let previous = existing(ids.get(slot)?)?;
            if previous.diamond {
                if !previous.order.entity {
                    *ids.get_mut(slot)? = layer;
                    continue;
                }
                ids.remove(slot);
            }
        }
        if attached(tile, ids.iter().filter_map(existing)) {
            continue;
        }
        if tile.order.tree {
            if tile.order.needs_natural
                && !ids
                    .iter()
                    .filter_map(existing)
                    .find(|t| t.floor)
                    .is_some_and(|t| t.order.natural)
            {
                continue;
            }
            if let Some(slot) = ids
                .iter()
                .position(|id| existing(id).is_some_and(|t| t.order.tree))
            {
                ids.remove(slot);
            }
        }
        if tile.door == 0
            && (cuts(tile) != 0 || tile.ordered_wall || tile.door_frame != 0)
            && let Some(last) = ids
                .iter()
                .rposition(|id| existing(id).is_some_and(|t| t.door != 0))
        {
            ids.insert(last, layer);
        } else {
            ids.push(layer);
        }
    }
    (ids.len() <= usize::from(i8::MAX.cast_unsigned()) + 1).then_some(Order(ids))
}

#[cfg(test)]
#[path = "tests/map_order.rs"]
mod tests;
