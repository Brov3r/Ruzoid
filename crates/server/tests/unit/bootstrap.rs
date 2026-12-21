//! Startup state, option secrecy and independent world preparation.
use super::*;

/// A persisted world is reused across restarts without sharing account secrets.
///
/// # Errors
///
/// Propagates storage, settings or query failures.
///
/// # Panics
///
/// Fails on an unstable reset or exposure of either password.
#[test]
fn saved_identity_and_options() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let world = restore(&db)?;
    assert_eq!(world, restore(&db)?);
    let config: Settings = toml::from_str(
        "motd=\"Hello\\nWorld\"\nname='Local QA'\npassword='synthetic-game'\n[rcon]\npassword='synthetic-rcon'",
    )?;
    let public = public_options(&config, 7, &world);
    assert!(public.contains(&("ServerWelcomeMessage".into(), "Hello <LINE> World".into())));
    assert!(public.contains(&("MaxPlayers".into(), "7".into())));
    assert!(public.contains(&("PublicName".into(), "Local QA".into())));
    assert!(public.contains(&("ResetID".into(), world.reset_id.to_string())));
    assert!(
        !public
            .iter()
            .any(|(k, v)| k.contains("Password") || v.contains("synthetic"))
    );
    Ok(())
}

/// Prepares two equivalent worlds with only server settings and the same database.
///
/// # Errors
///
/// Propagates startup or packet encoding errors.
///
/// # Panics
///
/// Fails if a restart changes the transmitted registry, spawn lists or world identity.
#[test]
fn independent_startup() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let cfg = Settings::default();
    let first = prepare(&cfg, &db)?;
    let next = prepare(&cfg, &db)?;
    assert_eq!(first.setup.regions.len(), 4);
    assert_eq!(first.setup.regions, next.setup.regions);
    assert_eq!(first.content.reset_id, next.content.reset_id);
    assert_eq!(first.setup.details.count(), next.setup.details.count());
    for part in 0..first.setup.details.count() {
        let slot = protocol::world::Slot(0);
        assert_eq!(
            first.setup.details.part(part, slot)?,
            next.setup.details.part(part, slot)?
        );
    }
    Ok(())
}
