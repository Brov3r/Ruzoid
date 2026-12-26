//! Optional freedesktop launcher and icon for a portable Linux installation.

use anyhow::{Context, ensure};
use std::{fs::OpenOptions, io::Write, path::Path};

/// Exports the project logo and a terminal launcher beside the absolute `executable`.
///
/// The desktop specification processes string escapes before command quoting.
/// The quoted path cannot contain field codes or an equals sign.
///
/// # Errors
///
/// Rejects paths that cannot be represented, existing files and write failures.
/// A failed export can leave a partial launcher or icon next to the executable.
pub(super) fn export(executable: &Path) -> anyhow::Result<()> {
    let path = executable.to_str().context("desktop path requires UTF-8")?;
    ensure!(
        !path.contains(['%', '=']) && !path.chars().any(char::is_control),
        "unsupported character in desktop executable path"
    );
    let mut command = String::new();
    for ch in path.chars() {
        match ch {
            '\\' => command.push_str(r"\\\\"),
            '"' | '$' | '`' => {
                command.push_str(r"\\");
                command.push(ch);
            }
            _ => command.push(ch),
        }
    }
    let icon = executable.with_file_name("Ruzoid.png");
    let icon_path = icon.to_str().context("desktop icon path requires UTF-8")?;
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Ruzoid\nComment={}\n\
         Exec=\"{command}\"\nIcon={}\nTerminal=true\nCategories=Game;\n",
        env!("CARGO_PKG_DESCRIPTION"),
        icon_path.replace('\\', "\\\\"),
    );
    let launcher = executable.with_file_name("Ruzoid.desktop");
    ensure!(!launcher.try_exists()?, "Ruzoid.desktop already exists");
    std::fs::File::create_new(icon)
        .context("create Ruzoid.png")?
        .write_all(include_bytes!("../../../assets/ruzoid-256.png"))
        .context("write Ruzoid.png")?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o755);
    options
        .open(launcher)
        .context("create Ruzoid.desktop")?
        .write_all(entry.as_bytes())
        .context("write Ruzoid.desktop")
}

#[cfg(test)]
#[path = "../tests/unit/desktop.rs"]
mod tests;
