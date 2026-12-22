//! Startup validation and the synthetic Build 42 comparison vector.
use super::*;

/// Compares the derived value to the installed PZcrypt implementation.
///
/// # Panics
///
/// Fails on a wrong salt, version, cost or empty password behavior.
#[test]
fn password_vector() {
    assert_eq!(
        transport_secret("ruzoid-test").unwrap(),
        b"$2a$12$O/BFHoDFPrfFaNPAACmWpuvIMnvJvJVsh1BQqOhLuuqDiidcMjIkm"
    );
    assert!(transport_secret("").unwrap().is_empty());
    assert!(transport_secret(&"a".repeat(80)).is_err());
}

/// Settings keep administration and transport credentials separate.
///
/// # Panics
///
/// Fails on unknown keys, invalid bounds, unexpected defaults or mixed credentials.
#[test]
fn config() {
    let cfg = Settings::parse(include_str!("../../../../server.example.toml")).unwrap();
    assert_eq!(cfg.logging.console, LevelFilter::INFO);
    assert_eq!(cfg.logging.file, LevelFilter::INFO);
    let cfg = Settings::parse(
        "password='one'\n[rcon]\npassword='two'\n[logging]\nconsole='warn'\nfile='off'",
    )
    .unwrap();
    assert_eq!(cfg.password, "one");
    assert_eq!(cfg.rcon.password, "two");
    assert_eq!(cfg.logging.console, LevelFilter::WARN);
    assert_eq!(cfg.logging.file, LevelFilter::OFF);
    for input in [
        "port=0",
        "max_connections=129",
        "name=''",
        "[logging]\nfile='typo'",
        "typo=3",
        "database='other.sqlite3'",
        "[auth]\nmax_players=0",
        "[auth]\nmax_players=129",
        "[auth]\npending_handshakes=0",
        "[auth]\npending_handshakes=1025",
        "[auth]\nattempts_per_minute=0",
        "[auth]\nlogin_timeout_secs=601",
        "[rcon]\nunknown=true",
    ] {
        assert!(Settings::parse(input).is_err());
    }
}

/// Transport capacity is independent of the one-byte world slot.
///
/// # Panics
///
/// Fails if an existing configuration changes its budget or a larger
/// handshake reserve changes the advertised game capacity.
#[test]
fn handshake_reserve() {
    let standard = Settings::parse("[auth]\nmax_players=128").unwrap();
    assert_eq!(standard.auth.pending_handshakes, 256);
    let large = Settings::parse("[auth]\npending_handshakes=1024").unwrap();
    assert_eq!(large.auth.pending_handshakes, 1024);
    assert_eq!(large.auth.max_players, 32);
}

/// First startup embeds the example. Subsequent loads preserve all original bytes.
///
/// # Errors
///
/// Propagates temporary file creation, loading and cleanup errors.
///
/// # Panics
///
/// Fails on a missing default, lost user edit or overwritten invalid configuration.
#[test]
fn first_start_and_reload() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("ruzoid-settings-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join("server.toml");
    let cfg = Settings::load(&path)?;
    assert_eq!(cfg.port, 16261);
    assert_eq!(
        std::fs::read(&path)?,
        include_bytes!("../../../../server.example.toml")
    );
    let custom =
        "# keep this comment\nport=40001\npassword='synthetic'\n[rcon]\npassword='different'\n";
    std::fs::write(&path, custom)?;
    let loaded = Settings::load(&path)?;
    assert_eq!(loaded.port, 40001);
    assert_eq!(loaded.password, "synthetic");
    assert_eq!(loaded.rcon.password, "different");
    assert_eq!(std::fs::read_to_string(&path)?, custom);
    for input in ["", "port=-1", "[invalid"] {
        std::fs::write(&path, input)?;
        assert!(Settings::load(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path)?, input);
    }
    std::fs::remove_file(path)?;
    std::fs::remove_dir(dir)?;
    Ok(())
}

/// The public greeting is bounded before and after line break conversion.
///
/// # Panics
///
/// Fails on an incorrect default, a wrong byte limit or invalid control characters.
#[test]
fn public_greeting() {
    let cfg = Settings::parse(include_str!("../../../../server.example.toml")).unwrap();
    assert!(cfg.motd.is_empty());
    let greeting = "é".repeat(2048);
    assert!(Settings::parse(&format!("motd='{greeting}'")).is_ok());
    assert!(Settings::parse(&format!("motd='{greeting}x'")).is_err());
    assert!(Settings::parse(r#"motd="bad\ttext""#).is_err());
    let breaks = "\\n".repeat(4096);
    assert!(Settings::parse(&format!("motd=\"{breaks}\"")).is_err());
}
