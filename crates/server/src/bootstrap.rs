//! Prepares the initial Ruzoid world and its shared game messages before UDP startup.
use crate::{registry::Registry, settings::Settings};
use anyhow::Context;
use protocol::{
    character::Definitions,
    loading::{Resources, Service},
    login::RegionId,
    world::{ConnectionDetails, InitialState, Parts, spawn_region},
};
use rusqlite::Connection;
use world::World;

/// Server-owned static data used after delivery of the world description.
pub(crate) struct Content {
    /// Ordered resource replies shared across sessions.
    pub(crate) resources: Resources,
    /// Radio stations for this world.
    pub(crate) station: Vec<u8>,
    /// Initial fishing conditions.
    pub(crate) fishing: Vec<u8>,
    /// Trusted base clothing and skill metadata.
    pub(crate) definitions: std::sync::Arc<Definitions>,
    /// Catalog choices validated at character creation and recovery.
    pub(crate) editor: std::sync::Arc<crate::registry::Editor>,
    /// Effective spawn points after applying operator rules.
    pub(crate) spawns: Vec<(String, Vec<world::Profession>)>,
    /// Saved world key for all profile queries.
    pub(crate) reset_id: i32,
    /// Emergency frequency advertised in ConnectionDetails, in kHz.
    pub(crate) frequency: u32,
    /// Persistent world creation time in Unix seconds.
    pub(crate) last_wipe: u32,
}

/// Read-only world data shared across the UDP loop.
pub(crate) struct Prepared {
    /// Persistent item identifiers used by the installed passenger vehicle.
    pub(crate) car_parts: crate::vehicles::sedan::Bindings,
    /// Catalog labels for bounded action diagnostics.
    pub(crate) actions: std::sync::Arc<crate::registry::ActionNames>,
    /// Pre-encoded table lamp states from the embedded catalog.
    pub(crate) lamps: std::sync::Arc<[crate::registry::Lamp]>,
    /// Model and component names shared with the fleet loader before admission.
    pub(crate) vehicles: std::sync::Arc<world::vehicles::Catalog>,
    /// The four spawn messages and connection details.
    pub(crate) setup: Bootstrap,
    /// Resources requested after the user finishes profile selection.
    pub(crate) content: Content,
}

/// Shared initial messages. Only the per-peer slot varies across transfers.
pub(crate) struct Bootstrap {
    /// Complete reliable messages before RakNet fragmentation.
    pub(crate) regions: Vec<Vec<u8>>,
    /// Pre-encoded connection data shared across every peer.
    pub(crate) details: Parts,
    /// Effective capacity used in both the role header and public settings.
    pub(crate) capacity: u8,
}

/// Initializes or restores the single saved world identity on `db`.
///
/// # Errors
///
/// Propagates storage errors or invalid saved values. A conflicting row
/// remains untouched when another startup already initialized the world.
pub(crate) fn restore(db: &Connection) -> anyhow::Result<World> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS world_state (
        id INTEGER PRIMARY KEY CHECK(id=1),
        seed INTEGER NOT NULL,
        created_at INTEGER NOT NULL
    ) STRICT;
    INSERT INTO world_state(id, seed, created_at) VALUES(1, random(), unixepoch())
    ON CONFLICT(id) DO NOTHING;",
    )?;
    let (seed, last_wipe): (i64, u32) = db.query_row(
        "SELECT seed,created_at FROM world_state WHERE id=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(World::new(seed.cast_unsigned(), last_wipe))
}

/// Builds a public allowlist using `settings`, effective `capacity` and `world`.
///
/// No private configuration structure crosses the encoding boundary.
fn public_options(settings: &Settings, capacity: u8, world: &World) -> Vec<(String, String)> {
    let auth = settings.auth;
    [
        ("AllowCoop", "false".into()),
        ("AllowNonAsciiUsername", auth.allow_non_ascii.to_string()),
        ("DefaultPort", settings.port.to_string()),
        ("DoLuaChecksum", "false".into()),
        ("LoginQueueEnabled", "false".into()),
        ("Map", "Muldraugh, KY".into()),
        ("MaxAccountsPerUser", auth.max_accounts_per_ip.to_string()),
        ("MaxPlayers", capacity.to_string()),
        ("Mods", String::new()),
        ("Open", auth.auto_register.to_string()),
        ("PingLimit", auth.ping_limit_ms.to_string()),
        ("Public", "false".into()),
        ("PublicName", settings.name.clone()),
        ("ResetID", world.reset_id.to_string()),
        ("ServerWelcomeMessage", settings.welcome_message()),
        ("VoiceEnable", "false".into()),
        ("WorkshopItems", String::new()),
    ]
    .into_iter()
    .chain(
        settings
            .faction_map
            .then(|| ("MapRemotePlayerVisibility", "2".to_owned())),
    )
    .map(|(key, value)| (key.to_owned(), value))
    .collect()
}

/// Pins the exact transmitted `dictionary` to `reset` in the caller's `db` transaction.
///
/// Existing worlds with the original 55 keys acquire their first binding only
/// after validating that prefix. An existing row is never overwritten.
///
/// # Errors
///
/// Propagates storage errors or a changed reset, build or registry assignment.
fn bind_dictionary(db: &Connection, reset: i32, dictionary: &[u8]) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS world_dictionary (
            id INTEGER PRIMARY KEY CHECK(id=1) REFERENCES world_state(id),
            reset_id INTEGER NOT NULL,
            build TEXT NOT NULL,
            registry BLOB NOT NULL
        ) STRICT;",
    )?;
    let values = rusqlite::params![reset, protocol::login::VERSION, dictionary];
    db.execute(
        "INSERT INTO world_dictionary(id,reset_id,build,registry)
         VALUES(1,?1,?2,?3) ON CONFLICT(id) DO NOTHING",
        values,
    )?;
    let matches: bool = db.query_row(
        "SELECT reset_id=?1 AND build=?2 AND registry=?3 FROM world_dictionary WHERE id=1",
        values,
        |row| row.get(0),
    )?;
    anyhow::ensure!(
        matches,
        "saved world dictionary mismatch, explicit migration required"
    );
    Ok(())
}

/// Prepares all initial game messages from `settings` and the validated `registry`.
///
/// The startup thread opens the embedded map indexes and restores the
/// world from `db` before entering Tokio.
///
/// # Errors
///
/// Propagates validation, database and encoding failures. A failed
/// preparation rolls back initialization of the world and its dictionary.
pub(crate) fn prepare(
    settings: &Settings,
    db: &Connection,
    registry: &Registry,
) -> anyhow::Result<Prepared> {
    world::storage::prepare().context("open embedded map indices")?;
    let mut spawns = world::regions();
    world::apply_spawns(&mut spawns, &settings.spawn)?;
    let sandbox = [
        ("StartYear", "1"),
        ("StartMonth", "7"),
        ("StartDay", "9"),
        ("StartTime", "2"),
        ("DayLength", "4"),
    ]
    .map(|(key, value)| (key.to_owned(), value.to_owned()));
    let capacity = u8::try_from(settings.auth.max_players)?;
    let mut regions = Vec::with_capacity(spawns.len());
    for (index, (name, jobs)) in spawns.iter().enumerate() {
        regions.push(
            spawn_region(RegionId(u32::try_from(index + 1)?), name, jobs).with_context(|| {
                format!("encode spawn region {name} within the RakNet fragment limit")
            })?,
        );
    }
    let tx = db.unchecked_transaction()?;
    let world = restore(&tx)?;
    let options = public_options(settings, capacity, &world);
    let details = ConnectionDetails {
        capacity,
        options: &options,
        sandbox: &sandbox,
        state: &InitialState {
            reset_id: world.reset_id,
            last_wipe: world.last_wipe,
            frequency: world.frequency,
            berry: world.berry,
            mushroom: world.mushroom,
        },
        dictionary: registry.dictionary(),
    }
    .encode()?;
    bind_dictionary(&tx, world.reset_id, details.dictionary_bytes())?;
    let content = Content {
        resources: Resources::new(u64::from(world.reset_id.unsigned_abs()), &[])?,
        station: Service::Radio.reply(world.frequency, world.reset_id)?,
        fishing: Service::Fishing.reply(world.frequency, world.reset_id)?,
        definitions: registry.definitions.clone(),
        editor: registry.editor.clone(),
        spawns,
        reset_id: world.reset_id,
        frequency: world.frequency,
        last_wipe: world.last_wipe,
    };
    tx.commit()?;
    tracing::debug!(
        dictionary_bytes = details.dictionary_bytes().len(),
        parts = details.count(),
        "world dictionary bound"
    );
    Ok(Prepared {
        car_parts: crate::vehicles::sedan::bindings(registry.dictionary().items)?,
        actions: registry.actions.clone(),
        lamps: registry.lamps.clone(),
        vehicles: registry.vehicles.clone(),
        setup: Bootstrap {
            regions,
            details,
            capacity,
        },
        content,
    })
}

#[cfg(test)]
#[path = "../tests/unit/bootstrap.rs"]
mod tests;
