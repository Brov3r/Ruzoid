//! Account maintenance must coexist with the live UDP process.
use std::{fs, process::Command};

/// A running server owns the file logger. Local ban operations still use its database.
///
/// # Errors
///
/// Propagates temporary directory, lock, invocation and cleanup failures.
///
/// # Panics
///
/// Fails if a command cannot complete while the log lock is held.
#[test]
fn command_with_active_log() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("ruzoid-command-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let executable = dir.join("server.exe");
    fs::copy(env!("CARGO_BIN_EXE_server"), &executable)?;
    let logs = dir.join("logs");
    fs::create_dir(&logs)?;
    let lock = fs::File::create_new(logs.join(".ruzoid.lock"))?;
    lock.try_lock()?;
    let result = Command::new(executable)
        .current_dir(&dir)
        .args(["account", "ban", "Tester"])
        .output()?;
    drop(lock);
    fs::remove_dir_all(dir)?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}
