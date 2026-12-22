//! Tracks code-derived variants independently of the captured fixture suite.

use std::{env, fs, path::PathBuf};

/// Marks a synthetic example of `id` after the wire assertions succeed.
///
/// This writes no bytes and never creates a captured-game marker. A nested
/// type is counted only after exercising it through its parent envelope.
///
/// # Panics
///
/// Fails on an invalid ordinal or a coverage directory that cannot be created.
pub(super) fn record(id: u16) {
    assert!(id < 306);
    if let Some(dir) = env::var_os("RUZOID_PACKET_COVERAGE") {
        fs::create_dir_all(PathBuf::from(dir).join(format!("reference-{id}")))
            .expect("record reference layout");
    }
}
