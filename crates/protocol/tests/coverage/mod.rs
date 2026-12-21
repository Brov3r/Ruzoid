//! Collects distinct packet IDs from successful fixture assertions for the README.

use std::{env, fs, path::PathBuf};

/// Records one complete game envelope or RakNet message from `body`.
///
/// Pass the inner control body for connected RakNet messages. The outer
/// data and acknowledgement frames are excluded from the count. With
/// `RUZOID_PACKET_COVERAGE` unset this has no side effects. Otherwise each
/// ID gets one empty directory shared by all test threads and processes.
/// No payload bytes or account data are saved.
///
/// # Panics
///
/// Fails collection on an incomplete header or an unwritable output path.
pub(super) fn record(body: &[u8]) {
    let Some(root) = env::var_os("RUZOID_PACKET_COVERAGE") else {
        return;
    };
    let key = match body {
        [0x84 | 0x8c | 0xa0 | 0xc0, ..] => return,
        [0x86, hi, lo, ..] => format!("game-{}", u16::from_be_bytes([*hi, *lo])),
        [] | [0x86, ..] => panic!("missing packet ID in coverage fixture"),
        [id, ..] => format!("raknet-{id}"),
    };
    fs::create_dir_all(PathBuf::from(root).join(key)).expect("record packet coverage");
}
