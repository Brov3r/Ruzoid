//! Resolves the immutable Build 42 connection registers before serving players.

use anyhow::{Context, ensure};
use protocol::{character::Definitions, world::Dictionary};
use rusqlite::Connection;
use std::{collections::HashSet, sync::Arc};

mod editor;
mod lamps;

/// Validated entity key, orientation, sprite name and dictionary ID for each wall face.
const WALL_FACES: [(&str, bool, &str, i32); 8] =
    include!(concat!(env!("OUT_DIR"), "/wall_faces.rs"));

/// Finds the authoritative sprite name and ID for `kind` and `north`.
///
/// Unsupported wall stages have no active mapping.
pub(crate) fn wall_face(
    kind: protocol::objects::construction::WallKind,
    north: bool,
) -> Option<(&'static str, protocol::objects::SpriteId)> {
    WALL_FACES
        .iter()
        .find(|(key, n, _, _)| *key == kind.entity() && *n == north)
        .map(|&(_, _, name, id)| (name, protocol::objects::SpriteId(id)))
}

/// Prevalidated independent lamp projections for the base map.
pub(crate) use lamps::Lamp;

/// Immutable character eligibility checks for admission.
pub(crate) use editor::Editor;

/// Catalog-owned display names for timed-action diagnostics.
///
/// Lookup never grants permission to run an action.
#[derive(Default)]
pub(crate) struct ActionNames {
    /// Validated identifiers from the embedded action register.
    keys: HashSet<String>,
}

/// Keeps client-controlled strings out of the server logs.
impl ActionNames {
    /// Loads the action identifiers from `catalog` before starting the tick.
    ///
    /// # Errors
    ///
    /// Rejects SQL errors and keys that are not short ASCII identifiers.
    fn load(catalog: &Connection) -> anyhow::Result<Self> {
        let keys = catalog
            .prepare("SELECT name FROM catalog WHERE kind='action'")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<HashSet<String>>>()?;
        ensure!(
            keys.iter().all(|key| (1..=64).contains(&key.len())
                && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')),
            "invalid action catalog identifier"
        );
        Ok(Self { keys })
    }

    /// Returns a trusted catalog entry for `kind` or the fixed label `Other`.
    pub(crate) fn label(&self, kind: &str) -> &str {
        self.keys.get(kind).map_or("Other", String::as_str)
    }
}

/// Owned short names in the exact order required by the dictionary encoder.
///
/// Only startup uses this allocation. Sessions share the resulting encoded block.
pub(crate) struct Registry {
    /// Base items in persistent ID order, starting with the existing wardrobe.
    items: Vec<String>,
    /// Base entities continuing the same signed short ID space.
    entities: Vec<String>,
    /// Independent erosion names in byte ID order.
    objects: Vec<String>,
    /// Sprite configurations with their signed version bit patterns.
    sprites: Vec<(String, i64)>,
    /// Overlay configurations in their own short ID space.
    overlays: Vec<(String, i64)>,
    /// Item and character effects shared with save validation.
    pub(crate) definitions: Arc<Definitions>,
    /// Starting point budgets, granted traits and exclusions.
    pub(crate) editor: Arc<Editor>,
    /// Shared name bindings for parked vehicles, parts and passenger places.
    pub(crate) vehicles: Arc<world::vehicles::Catalog>,
    /// Timed-action labels shared with the simulation owner.
    pub(crate) actions: Arc<ActionNames>,
    /// Immutable table lamps with confirmed supporting furniture.
    pub(crate) lamps: Arc<[Lamp]>,
}

/// Loads independent registers and exposes a borrowed encoding input.
impl Registry {
    /// Reads five registers, vehicle declarations and character rules from the verified `catalog`.
    ///
    /// The current encoder assigns wire IDs by position. Require every
    /// stored world ID to agree before dropping the numeric column.
    ///
    /// # Errors
    ///
    /// Rejects SQL errors, an invalid module, holes, retired or interleaved
    /// assignments, missing versions or incomplete Build 42.23.0 registers.
    pub(crate) fn load(catalog: &Connection) -> anyhow::Result<Self> {
        let mut items = Vec::new();
        let mut entities = Vec::new();
        let mut statement = catalog.prepare(
            "SELECT kind,name,id FROM catalog
             WHERE kind IN ('item','entity','retired_item','retired_entity') ORDER BY id",
        )?;
        let mut records = statement.query([])?;
        while let Some(record) = records.next()? {
            let kind: String = record.get(0)?;
            let name: String = record.get(1)?;
            let id: i16 = record.get(2)?;
            ensure!(
                usize::try_from(id)? == items.len() + entities.len(),
                "non-contiguous world registry at {name}"
            );
            let short = name
                .strip_prefix("Base.")
                .filter(|s| !s.is_empty())
                .context("invalid Base dictionary key")?
                .to_owned();
            match kind.as_str() {
                "item" if entities.is_empty() => items.push(short),
                "entity" => entities.push(short),
                _ => anyhow::bail!("unsupported world registry layout at {name}"),
            }
        }
        let objects = catalog
            .prepare("SELECT name FROM catalog WHERE kind='erosion' ORDER BY name")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        let mut versions = catalog.prepare(
            "SELECT name,properties->>'version' FROM catalog WHERE kind=? ORDER BY name",
        )?;
        let mut scripts = |kind: &str| {
            versions
                .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<Vec<(String, i64)>>>()
        };
        let sprites = scripts("sprite_config")?;
        let overlays = scripts("sprite_overlay")?;
        let counts = (
            items.len(),
            entities.len(),
            objects.len(),
            sprites.len(),
            overlays.len(),
        );
        ensure!(
            counts == (5093, 219, 46, 210, 8),
            "unexpected Build 42.23.0 registers {counts:?}"
        );
        let (_, mut definitions) = crate::wardrobe::world_dictionary()?;
        crate::wardrobe::load_plain(catalog, &mut definitions)?;
        let editor = Editor::load(catalog, &mut definitions)?;
        Ok(Self {
            items,
            entities,
            objects,
            sprites,
            overlays,
            definitions: Arc::new(definitions),
            editor: Arc::new(editor),
            vehicles: Arc::new(crate::vehicles::catalog(catalog)?),
            actions: Arc::new(ActionNames::load(catalog)?),
            lamps: Lamp::load(catalog)?,
        })
    }

    /// Borrows all registers for a single world description.
    pub(crate) fn dictionary(&self) -> Dictionary<'_> {
        Dictionary {
            items: &self.items,
            entities: &self.entities,
            objects: &self.objects,
            sprites: &self.sprites,
            overlays: &self.overlays,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/registry.rs"]
mod tests;
