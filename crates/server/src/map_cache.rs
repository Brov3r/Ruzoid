//! Optional disk cache of immutable map directories, used only before Tokio.

use std::{
    fs::{self, File},
    hash::{BuildHasher, RandomState},
    io,
    path::Path,
    time::Instant,
};

/// Tries the regular file at `path` before any map lookup.
///
/// Returns false for a missing, outdated or damaged image. None of those
/// cases can publish even one of the directories.
///
/// # Errors
///
/// Propagates other I/O failures. Never follow or replace a special file.
fn restore(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
        Ok(meta) if !meta.is_file() => {
            return Err(io::Error::other("expected a regular map cache file"));
        }
        Ok(_) => {}
    }
    match world::geometry::load_cache(File::open(path)?) {
        Ok(()) => Ok(true),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
            ) =>
        {
            tracing::debug!(reason = %error, "rebuilding stale or damaged map cache");
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// Publishes both directories at `path` with one same-directory rename.
///
/// An interrupted write cannot truncate the previous image. A fresh name
/// keeps unrelated processes and stale temporary files out of the way.
///
/// # Errors
///
/// Propagates creation, write, sync or replacement errors. On failure,
/// removes only the temporary file created by this call.
fn install(path: &Path) -> io::Result<()> {
    let nonce = RandomState::new().hash_one(std::process::id());
    let temp = path.with_extension(format!("{nonce:016x}.tmp"));
    let file = File::create_new(&temp)?;
    let written = world::geometry::write_cache(&file).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written.and_then(|()| fs::rename(&temp, path)) {
        if let Err(cleanup) = fs::remove_file(&temp) {
            tracing::warn!(reason = %cleanup, "could not remove incomplete map cache");
        }
        return Err(error);
    }
    Ok(())
}

/// Prepares the complete map using the existing catalog directory `data`.
///
/// Cache failures are recoverable because the executable owns the source
/// data. Load before opening player storage and starting the simulation.
/// No cache handle survives startup.
///
/// # Errors
///
/// Returns an error if the authoritative embedded indexes cannot be opened.
pub(crate) fn prepare(data: &Path) -> io::Result<()> {
    let start = Instant::now();
    let path = data.join("map.cache");
    let status = restore(&path);
    world::storage::prepare()?;
    let source = match status {
        Ok(true) => "cache",
        Ok(false) => match install(&path) {
            Ok(()) => "rebuilt",
            Err(error) => {
                tracing::warn!(reason = %error, "could not install map cache, using embedded map");
                "embedded"
            }
        },
        Err(error) => {
            tracing::warn!(reason = %error, "could not read map cache, using embedded map");
            "embedded"
        }
    };
    tracing::info!(
        source,
        prepare_us = start.elapsed().as_micros(),
        "map indexes ready"
    );
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/map_cache.rs"]
mod tests;
