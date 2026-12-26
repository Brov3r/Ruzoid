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
    let first = prepare(&cfg, &db, crate::test_registry::registry())?;
    let next = prepare(&cfg, &db, crate::test_registry::registry())?;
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

/// Adopts a legacy world once and detects dictionary drift before serving a new session.
///
/// # Errors
///
/// Propagates initialization, query and serialization failures.
///
/// # Panics
///
/// Fails on a replaced reset ID, an unbound world or an overwritten conflict.
#[test]
fn world_binding() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let legacy = restore(&db)?;
    let registry = crate::test_registry::registry();
    let mut cfg = Settings::default();
    let first = prepare(&cfg, &db, registry)?;
    assert_eq!(first.content.reset_id, legacy.reset_id);
    let registered: Vec<u8> =
        db.query_row("SELECT registry FROM world_dictionary", [], |r| r.get(0))?;
    assert_eq!(registered, first.setup.details.dictionary_bytes());
    assert!(registered.starts_with(include_bytes!(
        "../../../protocol/tests/fixtures/world-dictionary.bin"
    )));
    assert!(registered.ends_with(b"\x00\x15DICTIONARY_PACKET_END"));
    cfg.name = "Changed name".into();
    let next = prepare(&cfg, &db, registry)?;
    assert_eq!(registered, next.setup.details.dictionary_bytes());
    db.execute("UPDATE world_dictionary SET registry=x'00'", [])?;
    let error = prepare(&cfg, &db, registry).err().unwrap();
    assert!(error.to_string().contains("dictionary mismatch"));
    let stored: Vec<u8> =
        db.query_row("SELECT registry FROM world_dictionary", [], |r| r.get(0))?;
    assert_eq!(stored, [0]);
    assert_eq!(legacy, restore(&db)?);
    Ok(())
}

/// Checks map position sharing is opt-in and advertises only the faction mode.
///
/// # Errors
///
/// Propagates database or configuration setup errors.
///
/// # Panics
///
/// Fails on unintended public coordinates or disagreement with the client policy.
#[test]
fn faction_map_policy() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let world = restore(&db)?;
    let policy = |cfg: &Settings| {
        public_options(cfg, 7, &world)
            .into_iter()
            .find_map(|(name, value)| (name == "MapRemotePlayerVisibility").then_some(value))
    };
    assert_eq!(policy(&Settings::default()), None);
    let enabled: Settings = toml::from_str("faction_map = true")?;
    assert_eq!(policy(&enabled).as_deref(), Some("2"));
    Ok(())
}
