//! Base-map lighting for the independently checked table lamp addresses.

use anyhow::{Context, ensure};
use protocol::objects::{Object, Square};
use rusqlite::Connection;
use std::sync::Arc;

/// One verified table lamp at its verified map address.
pub(crate) struct Lamp {
    /// Position used by the bounded object visibility queue.
    pub(crate) square: Square,
    /// Shared reliable ID 214 for this exact fixture.
    pub(crate) body: Arc<[u8]>,
}

/// Resolves indexed dresser lamps against the embedded storage and sprite catalogs.
impl Lamp {
    /// Checks the supporting slot and reads sprite colors from the embedded `catalog`.
    ///
    /// # Errors
    ///
    /// Rejects missing or changed bindings, unsupported colors, duplicate
    /// locations, invalid address encodings and catalog failures before admission.
    pub(super) fn load(catalog: &Connection) -> anyhow::Result<Arc<[Self]>> {
        let mut lookup = catalog.prepare(
            "SELECT properties->>'lightR', properties->>'lightG', properties->>'lightB'
             FROM catalog WHERE kind='tile' AND name=?1
             AND properties->>'lightswitch'='' AND properties->>'IsMoveAble'=''
             AND properties->>'IsTableTop'='' AND properties->>'CustomName'='Lamp'
             AND properties->>'SpriteGridPos' IS NULL",
        )?;
        let mut colors = std::collections::HashMap::new();
        let mut lamps = Vec::new();
        let mut previous = None;
        for (position, index, variant) in world::geometry::table_lamps() {
            let [x, y, floor] = position;
            let z = i8::try_from(floor)?;
            let square = Square { x, y, z };
            ensure!(
                previous.is_none_or(|old| old < (x, y, z.to_be_bytes())),
                "invalid lamp order at {square:?}"
            );
            previous = Some((x, y, z.to_be_bytes()));
            ensure!(
                world::storage::lookup(position, index - 1, 0)
                    .is_some_and(|slot| slot.profile == world::loot::Profile::Dresser),
                "missing table lamp support at {square:?}"
            );
            let rgb = if let Some(&known) = colors.get(&variant) {
                known
            } else {
                let name = format!("lighting_indoor_01_{variant}");
                let [r, g, b] = lookup
                    .query_row([&name], |row| {
                        Ok([row.get::<_, String>(0)?, row.get(1)?, row.get(2)?])
                    })
                    .with_context(|| format!("invalid lamp sprite {name}"))?;
                let color = [r.parse()?, g.parse()?, b.parse()?];
                colors.insert(variant, color);
                color
            };
            let body = Object { square, index }.table_lamp(rgb)?;
            lamps.push(Self {
                square,
                body: body.into(),
            });
        }
        Ok(lamps.into())
    }
}
