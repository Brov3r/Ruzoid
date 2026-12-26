//! Exercises standalone catalog deployment without a game or an existing world.

use anyhow::Context;
use rusqlite::{Connection, OpenFlags};
use std::{fs, path::Path, process::Command};

/// Captures a catalog query using `exe` from a separate empty launch directory.
///
/// # Errors
///
/// Propagates process and output decoding errors or a failed command.
fn query(exe: &Path, args: &[&str]) -> anyhow::Result<String> {
    let output = Command::new(exe)
        .current_dir(exe.with_file_name("launch"))
        .arg("--catalog")
        .args(args)
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

/// Checks the independent Build 42 counts and representative links in `db`.
///
/// # Errors
///
/// Propagates SQLite access and type errors.
///
/// # Panics
///
/// Fails on missing categories, shifted IDs, lost template fields or broken links.
fn verify(db: &Connection) -> anyhow::Result<()> {
    for (kind, expected) in [
        ("item", 5093),
        ("entity", 219),
        ("erosion", 46),
        ("sprite_config", 210),
        ("sprite_overlay", 8),
        ("tile", 60779),
        ("character_profession", 25),
        ("character_trait", 97),
        ("vehicle", 241),
        ("perk", 47),
        ("clip", 2236),
        ("animation_node", 2965),
        ("action_group", 28),
        ("body_part", 17),
    ] {
        let count: u32 = db.query_row("SELECT total FROM counts WHERE kind=?", [kind], |r| {
            r.get(0)
        })?;
        assert_eq!(count, expected, "{kind}");
    }
    let skills: u32 = db.query_row("SELECT count(*) FROM skills", [], |r| r.get(0))?;
    assert_eq!(skills, 35);
    let valid: bool = db.query_row(
        "SELECT
          (SELECT name FROM catalog WHERE kind='item' AND id=32)='Base.Hat_Fedora'
          AND (SELECT name FROM catalog WHERE kind='item' AND id=54)='Base.Moveable'
          AND (SELECT properties->>'ItemType' FROM catalog WHERE kind='item' AND name='Base.Axe')='base:weapon'
          AND (SELECT properties->>'$.XPBoosts.Nimble' FROM catalog
                WHERE kind='character_profession' AND name='base:burglar')=2
          AND (SELECT properties->>'$.xp[0]' FROM skills WHERE name='Fitness')=1500
          AND (SELECT properties->>'OpenTile' FROM catalog
                WHERE kind='tile' AND id=16384)='fixtures_windows_01_2'
          AND (SELECT properties->>'$.clips[0]' FROM catalog
                WHERE kind='animation_node' AND name='zombie/idle/defaultIdle')='Zombie_Idle'
          AND (SELECT properties->>'maxSpeed'=90 AND json_array_length(properties,'$.passenger')=4
                FROM catalog WHERE kind='vehicle' AND name='CarNormal')
          AND NOT EXISTS (SELECT 1 FROM catalog WHERE kind IN ('tile_reference','clip_reference')
                          AND id IS NOT NULL)",
        [],
        |row| row.get(0),
    )?;
    assert!(valid);
    Ok(())
}

/// Deploys one binary, inspects the database and repairs a corrupt cache.
///
/// # Errors
///
/// Propagates temporary directory, copy, process, query and cleanup failures.
///
/// # Panics
///
/// Fails on unexpected output, misplaced files, damaged saves or accepted unknown keys.
#[test]
fn standalone_catalog() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("ruzoid-catalog-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let exe = dir.join(format!("Ruzoid{}", std::env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_Ruzoid"), &exe)?;
    let launch = dir.join("launch");
    fs::create_dir(&launch)?;
    let counts = query(&exe, &[])?;
    assert!(counts.contains(protocol::login::VERSION));
    assert!(counts.contains("item\t5093\n"));
    let data = dir.join("data");
    let entries = fs::read_dir(&data)?.collect::<Result<Vec<_>, _>>()?;
    assert_eq!(entries.len(), 1);
    let cache = entries.first().context("missing catalog")?.path();
    verify(&Connection::open_with_flags(
        &cache,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)?;
    let modified = cache.metadata()?.modified()?;
    let by_name = query(&exe, &["item", "Base.Bag_Schoolbag"])?;
    assert!(by_name.starts_with("43\tBase.Bag_Schoolbag\t"));
    assert_eq!(by_name, query(&exe, &["item", "#43"])?);
    assert_eq!(cache.metadata()?.modified()?, modified);
    let unknown = Command::new(&exe)
        .args(["--catalog", "skill", "MAX"])
        .output()?;
    assert!(!unknown.status.success());
    assert!(String::from_utf8(unknown.stderr)?.contains("no matching catalog entry"));
    let players = data.join("players.sqlite3");
    fs::write(&players, b"preserve world")?;
    fs::write(&cache, b"truncated")?;
    assert!(query(&exe, &["skill", "Woodwork"])?.contains("Crafting"));
    assert_eq!(fs::read(players)?, b"preserve world");
    assert!(fs::read_dir(launch)?.next().is_none());
    assert!(!dir.join("server.toml").exists());
    fs::remove_dir_all(dir)?;
    Ok(())
}
