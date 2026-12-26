//! Builds the cross-platform catalog and embeds Windows project metadata.

#[path = "build/catalog.rs"]
mod catalog;

use std::{env, fs, io::Write, path::PathBuf};

/// Packages the catalog on every host and links Windows resources for Windows targets.
///
/// # Errors
///
/// Returns an error if the catalog is invalid, Cargo's environment is incomplete, a numeric version
/// component exceeds 16 bits, or generating or compiling the resources fails.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut cargo = std::io::stdout().lock();
    writeln!(cargo, "cargo::rerun-if-changed=catalog.tsv")?;
    writeln!(cargo, "cargo::rerun-if-changed=build/catalog.rs")?;
    catalog::compile(&PathBuf::from(env::var("OUT_DIR")?))?;
    if env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }
    writeln!(cargo, "cargo::rerun-if-changed=ruzoid.rc.in")?;
    writeln!(cargo, "cargo::rerun-if-changed=../../assets/ruzoid.ico")?;
    let resource = PathBuf::from(env::var("OUT_DIR")?).join("ruzoid.rc");
    let source = format!(
        include_str!("ruzoid.rc.in"),
        major = env!("CARGO_PKG_VERSION_MAJOR").parse::<u16>()?,
        minor = env!("CARGO_PKG_VERSION_MINOR").parse::<u16>()?,
        patch = env!("CARGO_PKG_VERSION_PATCH").parse::<u16>()?,
        version = env!("CARGO_PKG_VERSION"),
        description = env!("CARGO_PKG_DESCRIPTION"),
        repository = env!("CARGO_PKG_REPOSITORY"),
    );
    fs::write(&resource, source)?;
    embed_resource::compile_for(
        resource,
        ["Ruzoid"],
        embed_resource::ParamsIncludeDirs(["../../assets"]),
    )
    .manifest_required()?;
    Ok(())
}
