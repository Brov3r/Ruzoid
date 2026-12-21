//! Size-limited UTF-8 logs and ZIP retention for one server process per directory.
//!
//! [`LogFile`] performs synchronous disk work at startup and on the file worker.
//! Rotation publishes a completed archive before removing any of its source logs.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDateTime, TimeDelta};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[cfg(test)]
#[path = "../../tests/unit/logging/files.rs"]
mod tests;

/// Maximum bytes in one log, equivalent to 10 MiB.
const MAX_BYTES: usize = 10 * 1024 * 1024;
/// Number of uncompressed logs that triggers archiving before the next file opens.
const MAX_LOGS: usize = 10;
/// Number of most recently modified server archives retained after rotation.
const MAX_ARCHIVES: usize = 50;
/// Local timestamp shared by file creation and strict name matching, down to milliseconds.
const STAMP: &str = "%Y-%m-%d_%H-%M-%S-%3f";

/// A rotating writer that owns exclusive access to a directory's server logs.
///
/// Each write supplies one UTF-8 event. Events that fit in a file stay together,
/// even if that leaves unused space in the previous file.
pub(super) struct LogFile {
    /// Directory containing the active log, completed logs and server archives.
    dir: PathBuf,
    /// Open handle that holds the directory's advisory lock for this writer's lifetime.
    _lock: File,
    /// Current output, absent during rotation or after a failed rotation.
    active: Option<File>,
    /// Byte budget left in the active file, zero when another file must be opened.
    remaining: usize,
    /// Whether the current run of consecutive write failures has reached the console reporter.
    reported_error: bool,
}

/// Manages the writer's directory lock, retention policy and per-file byte budget.
impl LogFile {
    /// Creates `dir` if needed and acquires its exclusive server lock.
    ///
    /// Returns a writer with a fresh, empty log after applying [`Self::rotate`].
    /// Dropping the writer releases the lock, leaving the lock file for reuse.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if directory creation, opening or acquiring the lock,
    /// or initial rotation fails. Another writer holding the lock prevents startup.
    pub(super) fn open(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        // Rotation must never archive another running server's active file.
        let lock = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(dir.join(".ruzoid.lock"))?;
        lock.try_lock().map_err(|error| {
            io::Error::other(format!(
                "cannot lock log directory {}: {error}",
                dir.display()
            ))
        })?;
        let mut writer = Self {
            dir,
            _lock: lock,
            active: None,
            remaining: 0,
            reported_error: false,
        };
        writer.rotate()?;
        Ok(writer)
    }

    /// Closes the current log and applies retention before opening a fresh one.
    ///
    /// Archives all matching logs at [`MAX_LOGS`] or more, then removes the oldest
    /// archives by modification time until at most [`MAX_ARCHIVES`] remain.
    /// Returns `Ok(())` with the full [`MAX_BYTES`] budget available.
    ///
    /// # Errors
    ///
    /// Returns an error if listing, archiving, pruning or creating a file fails.
    /// Earlier changes remain in effect. The next nonempty write retries rotation.
    fn rotate(&mut self) -> io::Result<()> {
        self.active = None;
        self.remaining = 0;
        let logs = matching(&self.dir, "log-", ".log")?;
        if logs.len() >= MAX_LOGS {
            archive(&self.dir, &logs)?;
        }
        let archives = matching(&self.dir, "ruzoid-", ".zip")?;
        for path in archives
            .iter()
            .take(archives.len().saturating_sub(MAX_ARCHIVES))
        {
            fs::remove_file(path)?;
        }
        let path = fresh_path(&self.dir, "log-", "log")?;
        self.active = Some(File::create_new(path)?);
        self.remaining = MAX_BYTES;
        Ok(())
    }

    /// Appends the UTF-8 event in `buf`, rotating before it would exceed the file limit.
    ///
    /// Splits oversized events at character boundaries. Returns `Ok(())` once all
    /// bytes have been written. An empty event leaves the current file unchanged.
    ///
    /// # Errors
    ///
    /// Rejects invalid UTF-8 before writing. Rotation or disk errors can leave a
    /// partial event on disk. The budget counts attempted bytes conservatively.
    fn append(&mut self, buf: &[u8]) -> io::Result<()> {
        let mut line = str::from_utf8(buf).map_err(io::Error::other)?;
        while !line.is_empty() {
            if line.len() > self.remaining && self.remaining < MAX_BYTES {
                self.rotate()?;
            }
            // Only a single event larger than a whole file may span files.
            let (part, rest) = line.split_at(line.floor_char_boundary(self.remaining));
            let file = self
                .active
                .as_mut()
                .ok_or_else(|| io::Error::other("no open log file"))?;
            self.remaining -= part.len();
            file.write_all(part.as_bytes())?;
            line = rest;
        }
        Ok(())
    }
}

/// Adapts the rotating writer to the background worker and reports failures once per outage.
impl Write for LogFile {
    /// Submits `buf` as one event and returns its byte length on success.
    ///
    /// # Errors
    ///
    /// Propagates [`Self::append`] errors and emits a console diagnostic on the
    /// first failure after a successful write or startup.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // tracing-appender does not propagate worker I/O errors to the caller.
        if let Err(error) = self.append(buf) {
            if !self.reported_error {
                self.reported_error = true;
                tracing::error!(target: "ruzoid::file_error", %error, directory = %self.dir.display(), "file logging failed");
            }
            return Err(error);
        }
        self.reported_error = false;
        Ok(buf.len())
    }

    /// Returns `Ok(())` immediately without requesting durable storage.
    ///
    /// # Errors
    ///
    /// This implementation cannot fail because it has no userspace buffer to flush.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Lists regular files in `dir` whose names match the server's timestamp format.
///
/// Requires an exact [`STAMP`] between `prefix` and `suffix`, including the
/// leading dot in the suffix. Searches only the immediate directory.
/// Returns paths ordered by modification time, oldest first, with path order
/// breaking ties. Skips symlinks, non-UTF-8 names and noncanonical timestamps.
///
/// # Errors
///
/// Returns an error if directory traversal or reading required metadata fails.
fn matching(dir: &Path, prefix: &str, suffix: &str) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if let Some(stamp) = name
            .to_str()
            .and_then(|s| s.strip_prefix(prefix)?.strip_suffix(suffix))
            && let Ok(time) = NaiveDateTime::parse_from_str(stamp, STAMP)
            && time.format(STAMP).to_string() == stamp
            && entry.file_type()?.is_file()
        {
            paths.push((entry.metadata()?.modified()?, entry.path()));
        }
    }
    paths.sort_unstable();
    Ok(paths.into_iter().map(|(_, path)| path).collect())
}

/// Finds an unused timestamped path in `dir`.
///
/// Combines `prefix`, a local timestamp and extension `ext` without its leading dot.
/// Advances the timestamp by one millisecond per collision. The returned path
/// is not reserved, so callers must still create files exclusively.
///
/// # Errors
///
/// Returns an error if a path cannot be checked or the timestamp overflows.
fn fresh_path(dir: &Path, prefix: &str, ext: &str) -> io::Result<PathBuf> {
    let mut time = Local::now().naive_local();
    loop {
        let path = dir.join(format!("{prefix}{}.{ext}", time.format(STAMP)));
        if !path.try_exists()? {
            return Ok(path);
        }
        time = time
            .checked_add_signed(TimeDelta::milliseconds(1))
            .ok_or_else(|| io::Error::other("log timestamp overflow"))?;
    }
}

/// Publishes a ZIP of `logs` in the locked directory `dir`, then removes the originals.
///
/// Returns `Ok(())` after the archive has been renamed into place and all source
/// files have been removed.
///
/// # Errors
///
/// Naming, creation, compression, synchronization or rename failures leave all
/// source logs intact. Cleanup failures can leave a temporary file. A source
/// removal failure leaves the published ZIP and any remaining originals.
fn archive(dir: &Path, logs: &[PathBuf]) -> io::Result<()> {
    let path = fresh_path(dir, "ruzoid-", "zip")?;
    let temp = path.with_extension("zip.part");
    let file = File::create_new(&temp)?;
    if let Err(error) = write_zip(file, logs).and_then(|()| fs::rename(&temp, path)) {
        fs::remove_file(&temp).map_err(|cleanup| {
            io::Error::other(format!(
                "{error}; failed to clean up {}: {cleanup}",
                temp.display()
            ))
        })?;
        return Err(error);
    }
    for log in logs {
        fs::remove_file(log)?;
    }
    Ok(())
}

/// Streams `logs` into the newly created temporary `file` using Deflate.
///
/// Uses each source's base name as its ZIP entry. Returns `Ok(())` after finishing
/// the archive and synchronizing the file with the filesystem.
///
/// # Errors
///
/// Returns an error for missing or non-UTF-8 base names, unreadable sources,
/// ZIP encoding failures or output I/O failures. The caller owns cleanup.
fn write_zip(file: File, logs: &[PathBuf]) -> io::Result<()> {
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for log in logs {
        let name = log
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| io::Error::other("invalid log file name"))?;
        zip.start_file(name, options)?;
        io::copy(&mut File::open(log)?, &mut zip)?;
    }
    zip.finish()?.sync_all()
}
