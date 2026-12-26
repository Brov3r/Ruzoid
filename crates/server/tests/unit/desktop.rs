//! Portable launcher generation and protection of existing local files.

use std::fs;

/// Checks freedesktop quoting, exact logo bytes and exclusive file creation.
///
/// # Errors
///
/// Propagates temporary directory, export, inspection and cleanup errors.
///
/// # Panics
///
/// Fails if the launcher changes its arguments, accepts a field code, points
/// to the wrong icon or replaces an existing file.
#[test]
fn portable_launcher() -> anyhow::Result<()> {
    let root = std::env::temp_dir().join(format!("ruzoid desktop {}", std::process::id()));
    fs::create_dir(&root)?;
    let executable = root.join("Ruzoid $test");
    let launcher = root.join("Ruzoid.desktop");
    let icon = root.join("Ruzoid.png");
    assert!(super::export(&root.join("Ruzoid%f")).is_err());
    assert!(!launcher.exists() && !icon.exists());
    super::export(&executable)?;
    let text = fs::read_to_string(&launcher)?;
    let image = fs::read(&icon)?;
    fs::write(&launcher, "custom")?;
    assert!(super::export(&executable).is_err());
    assert_eq!(fs::read_to_string(&launcher)?, "custom");
    fs::remove_dir_all(&root)?;
    assert!(text.contains("\nName=Ruzoid\n"));
    assert!(text.contains("\nTerminal=true\n"));
    assert!(text.contains("\nExec=\"") && text.contains("Ruzoid \\\\$test\"\n"));
    assert!(text.contains(&format!(
        "\nIcon={}\n",
        icon.display().to_string().replace('\\', "\\\\")
    )));
    assert_eq!(image, include_bytes!("../../../../assets/ruzoid-256.png"));
    Ok(())
}
