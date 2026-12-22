//! Synthetic native notification prefixes excluded from network coverage.

use protocol::reference::{Error, remote::RemoteNotice};

/// Checks each local event, including an unsigned index and uninterpreted suffix.
///
/// # Panics
///
/// Fails on prefix confusion, truncation acceptance or loss of trailing data.
#[test]
fn native_remote_prefixes() {
    for (id, event) in [
        (0x1f, RemoteNotice::Disconnected(255)),
        (0x20, RemoteNotice::Lost(255)),
        (0x21, RemoteNotice::Joined(255)),
    ] {
        assert_eq!(RemoteNotice::read(&[id, 255, 42]), Ok((event, &[42][..])));
        assert_eq!(RemoteNotice::read(&[id]), Err(Error::Length));
    }
    assert_eq!(RemoteNotice::read(&[]), Err(Error::Length));
    assert_eq!(RemoteNotice::read(&[0x15, 0]), Err(Error::Unsupported));
}
