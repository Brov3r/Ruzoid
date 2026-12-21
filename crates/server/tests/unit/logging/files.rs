//! Exercises file rotation, retention and recovery in isolated temporary directories.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Owns one test's temporary directory and removes its contents on drop.
struct TestDir(
    /// Path created exclusively for this test invocation.
    PathBuf,
);

/// Allocates independent directories for concurrently running tests.
impl TestDir {
    /// Returns a fresh directory identified by process ID and a process-local counter.
    ///
    /// # Panics
    ///
    /// Panics if the path already exists or the directory cannot be created.
    fn new() -> Self {
        /// Next directory number, shared across test threads within this process.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ruzoid-logs-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

/// Cleans up the test directory when its owner leaves scope.
impl Drop for TestDir {
    /// Removes the directory and all files created by the test.
    ///
    /// # Panics
    ///
    /// Panics if the directory tree cannot be removed.
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// Verifies exclusive ownership during a run and a fresh file after restarting.
///
/// # Panics
///
/// Fails on fixture errors, concurrent access or reuse of the first log.
#[test]
fn log_directory_is_exclusive_until_shutdown() {
    let dir = TestDir::new();
    let writer = LogFile::open(dir.0.clone()).unwrap();
    assert!(LogFile::open(dir.0.clone()).is_err());
    drop(writer);
    LogFile::open(dir.0.clone()).unwrap();
    assert_eq!(matching(&dir.0, "log-", ".log").unwrap().len(), 2);
}

/// Verifies that a record exceeding the remaining byte budget moves intact to a new log.
///
/// # Panics
///
/// Fails on I/O errors, an incorrect file count, an oversized file or a split record.
#[test]
fn rotates_before_a_record_exceeds_ten_mib() {
    let dir = TestDir::new();
    let mut writer = LogFile::open(dir.0.clone()).unwrap();
    writer.write_all(&vec![b'x'; 10 * 1024 * 1024 - 1]).unwrap();
    writer.write_all(b"next\n").unwrap();
    let logs = matching(&dir.0, "log-", ".log").unwrap();
    assert_eq!(logs.len(), 2);
    logs.iter()
        .for_each(|path| assert!(path.metadata().unwrap().len() <= 10 * 1024 * 1024));
    assert!(logs.iter().any(|path| fs::read(path).unwrap() == b"next\n"));
}

/// Exercises a multibyte character crossing the size limit in the first event.
///
/// # Panics
///
/// Fails on I/O errors, invalid UTF-8, an unexpected fragment or an extra file.
#[test]
fn oversized_event_preserves_utf8_without_an_empty_first_file() {
    let dir = TestDir::new();
    let mut writer = LogFile::open(dir.0.clone()).unwrap();
    let mut text = "x".repeat(MAX_BYTES - 1);
    text.push('界');
    writer.write_all(text.as_bytes()).unwrap();
    let logs = matching(&dir.0, "log-", ".log").unwrap();
    assert_eq!(logs.len(), 2);
    let mut parts: Vec<_> = logs
        .iter()
        .map(|path| fs::read_to_string(path).unwrap())
        .collect();
    // Modification times can tie while the second file is still open.
    parts.sort_by_key(String::len);
    assert_eq!(parts[0], "界");
    assert_eq!(parts[1], text[..MAX_BYTES - 1]);
}

/// Checks the contents of the eleventh run's ZIP and preservation of unrelated files.
///
/// # Panics
///
/// Fails on fixture or archive errors, unexpected retention, missing entries,
/// altered payloads or removal of unrelated files.
#[test]
fn eleventh_start_archives_ten_logs_and_retires_only_the_oldest_owned_zip() {
    let dir = TestDir::new();
    for i in 0..50 {
        let path = dir.0.join(format!("ruzoid-2025-01-01_00-00-00-{i:03}.zip"));
        let file = File::create(path).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(i + 1))
            .unwrap();
    }
    let unrelated = dir.0.join("ruzoid-backup.zip");
    let other_log = dir.0.join("log-other.log");
    fs::write(&unrelated, "keep").unwrap();
    fs::write(&other_log, "keep").unwrap();
    for i in 0..10 {
        let mut writer = LogFile::open(dir.0.clone()).unwrap();
        writeln!(writer, "run {i}").unwrap();
    }
    let logs = matching(&dir.0, "log-", ".log").unwrap();
    assert_eq!(logs.len(), 10);
    let expected: Vec<_> = logs
        .iter()
        .map(|p| {
            (
                p.file_name().unwrap().to_str().unwrap(),
                fs::read(p).unwrap(),
            )
        })
        .collect();
    let mut writer = LogFile::open(dir.0.clone()).unwrap();
    writer.write_all(b"new").unwrap();
    let archives = matching(&dir.0, "ruzoid-", ".zip").unwrap();
    assert_eq!(archives.len(), 50);
    assert!(!dir.0.join("ruzoid-2025-01-01_00-00-00-000.zip").exists());
    let mut archive = zip::ZipArchive::new(File::open(archives.last().unwrap()).unwrap()).unwrap();
    assert_eq!(archive.len(), 10);
    for (name, data) in expected {
        let mut entry = archive.by_name(name).unwrap();
        assert_eq!(entry.compression(), CompressionMethod::Deflated);
        let mut actual = Vec::new();
        io::copy(&mut entry, &mut actual).unwrap();
        assert_eq!(actual, data);
    }
    let current = matching(&dir.0, "log-", ".log").unwrap();
    assert_eq!(current.len(), 1);
    assert_eq!(fs::read(&current[0]).unwrap(), b"new");
    assert_eq!(fs::read(unrelated).unwrap(), b"keep");
    assert_eq!(fs::read(other_log).unwrap(), b"keep");
}

/// Simulates a missing second input after the first log has been copied into the ZIP.
///
/// # Panics
///
/// Fails on fixture errors, unexpected success, loss of the original or a leftover ZIP.
#[test]
fn interrupted_archive_keeps_originals_and_does_not_publish_a_zip() {
    let dir = TestDir::new();
    let first = dir.0.join("log-2026-01-01_00-00-00-000.log");
    let missing = dir.0.join("log-2026-01-01_00-00-00-001.log");
    fs::write(&first, "original").unwrap();
    assert!(archive(&dir.0, &[first.clone(), missing]).is_err());
    assert_eq!(fs::read(first).unwrap(), b"original");
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}
