//! Shared immutable catalog for startup and transport tests.

use crate::registry::Registry;
use std::{fs, sync::OnceLock};

/// Keeps one verified set of independent registers for all unit tests.
static REGISTRY: OnceLock<Registry> = OnceLock::new();

/// Loads the real embedded dictionary once and discards its temporary files.
///
/// # Panics
///
/// Fails on directory, catalog, registry or cleanup errors.
pub(crate) fn registry() -> &'static Registry {
    REGISTRY.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("ruzoid-registry-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let registry = Registry::load(&crate::catalog::open(&root).unwrap()).unwrap();
        fs::remove_dir_all(&root).unwrap();
        registry
    })
}
