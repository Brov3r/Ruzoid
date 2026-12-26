//! Server startup tests for replaceable, independent map data.

use super::*;
use std::io::{Seek, SeekFrom, Write};

/// Returns a newly created, test-owned data directory for `case`.
///
/// # Errors
///
/// Propagates creation errors, including any collision with an existing path.
fn directory(case: &str) -> io::Result<std::path::PathBuf> {
    let dir = std::env::temp_dir().join(format!("ruzoid-map-{case}-{}", std::process::id()));
    fs::create_dir(&dir)?;
    Ok(dir)
}

/// Checks cold installation, a read-only hit and replacement after data changes.
///
/// # Errors
///
/// Propagates startup or temporary filesystem failures.
///
/// # Panics
///
/// Fails on an incorrect hit, a partial replacement, a rewritten hit, a
/// leaked staging file or modification of the neighboring save.
#[test]
fn refresh_without_touching_saves() -> io::Result<()> {
    let data = directory("refresh")?;
    let path = data.join("map.cache");
    let save = data.join("players.sqlite3");
    fs::write(&save, b"preserve saved world")?;
    assert!(!restore(&path)?);
    prepare(&data)?;
    let installed = path.metadata()?;
    assert!(restore(&path)?);
    prepare(&data)?;
    assert_eq!(path.metadata()?.modified()?, installed.modified()?);

    let mut stale = File::options().write(true).open(&path)?;
    stale.seek(SeekFrom::End(-1))?;
    let original = fs::read(&path)?;
    stale.write_all(&[original.last().unwrap() ^ 1])?;
    drop(stale);
    assert!(!restore(&path)?);
    prepare(&data)?;
    assert!(fs::read(&path)? == original);
    fs::write(&path, b"truncated")?;
    prepare(&data)?;
    assert!(restore(&path)?);
    assert_eq!(fs::read(&save)?, b"preserve saved world");
    assert_eq!(fs::read_dir(&data)?.count(), 2);
    fs::remove_dir_all(data)
}

/// Keeps the server usable if the cache path is occupied by a directory.
///
/// # Errors
///
/// Propagates test setup, embedded initialization or cleanup errors.
///
/// # Panics
///
/// Fails if a special path is treated as an image or failed installation
/// leaves a temporary file or changes the existing directory.
#[test]
fn unusable_cache_preserves_embedded_fallback() -> io::Result<()> {
    let data = directory("fallback")?;
    let path = data.join("map.cache");
    fs::create_dir(&path)?;
    assert!(restore(&path).is_err());
    prepare(&data)?;
    assert!(install(&path).is_err());
    assert!(path.is_dir());
    assert_eq!(fs::read_dir(&data)?.count(), 1);
    fs::remove_dir_all(data)
}
