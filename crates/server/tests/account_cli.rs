//! Account maintenance must coexist with the live UDP process.
use std::{fs, process::Command};

/// A local ban uses the executable's files even from an unrelated working directory.
///
/// The live server keeps its log lock while the command initializes its
/// configuration and database. The launch directory must stay empty.
///
/// # Errors
///
/// Propagates temporary directory, lock, invocation and cleanup failures.
///
/// # Panics
///
/// Fails on log contention, misplaced files or a configurable database path.
#[test]
fn command_with_active_log() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("ruzoid-command-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let executable = dir.join("server.exe");
    fs::copy(env!("CARGO_BIN_EXE_server"), &executable)?;
    let launch = dir.join("launch");
    fs::create_dir(&launch)?;
    let logs = dir.join("logs");
    fs::create_dir(&logs)?;
    let lock = fs::File::create_new(logs.join(".ruzoid.lock"))?;
    lock.try_lock()?;
    let result = Command::new(executable)
        .current_dir(&launch)
        .args(["account", "ban", "Tester"])
        .output()?;
    drop(lock);
    let settings = fs::read_to_string(dir.join("server.toml"));
    let database = dir.join("data").join("players.sqlite3").is_file();
    let empty = fs::read_dir(launch)?.next().is_none();
    fs::remove_dir_all(dir)?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(empty && database);
    assert!(!settings?.contains("database"));
    Ok(())
}
