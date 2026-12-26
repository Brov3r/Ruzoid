//! Resolves the immutable Build 42 connection registers before serving players.

use anyhow::{Context, ensure};
use protocol::world::Dictionary;
use rusqlite::Connection;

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
}

/// Loads independent registers and exposes a borrowed encoding input.
impl Registry {
    /// Reads the five registers from the verified read-only `catalog`.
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
        Ok(Self {
            items,
            entities,
            objects,
            sprites,
            overlays,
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
