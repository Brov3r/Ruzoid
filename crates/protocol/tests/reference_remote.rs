//! Synthetic native notification prefixes excluded from network coverage.

use protocol::{
    raknet::{Control, Datagram, WireError},
    reference::{
        Error,
        remote::{ClientEffect, RemoteNotice},
    },
};
use std::{env, fs, path::PathBuf};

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

/// Rewrites only the local binding prefix and identifies the deferred client failure.
///
/// A coverage run records a separate native marker for each successful
/// case. These synthetic examples never contribute to transport coverage.
///
/// # Panics
///
/// Fails on an incorrect ID, signed index, wrong effect, changed suffix or
/// failure to write a requested coverage marker.
#[test]
fn native_writer_and_client_effects() {
    for (event, prefix, effect) in [
        (
            RemoteNotice::Disconnected(0),
            [0x1f, 0],
            ClientEffect::LogOnly,
        ),
        (
            RemoteNotice::Lost(128),
            [0x20, 128],
            ClientEffect::QueueConnectionLost,
        ),
        (
            RemoteNotice::Joined(255),
            [0x21, 255],
            ClientEffect::LogOnly,
        ),
    ] {
        assert_eq!(event.client_effect(), effect);
        let mut exact = [0; 2];
        event.write_prefix(&mut exact).unwrap();
        assert_eq!(exact, prefix);

        let mut buffer = [0, 0, 0x20, 3, 0xff];
        event.write_prefix(&mut buffer).unwrap();
        assert_eq!(buffer[..2], prefix);
        let (decoded, suffix) = RemoteNotice::read(&buffer).unwrap();
        assert_eq!(decoded, event);
        assert_eq!(suffix, &[0x20, 3, 0xff]);
        assert!(std::ptr::eq(suffix, &buffer[2..]));
        if let Some(dir) = env::var_os("RUZOID_PACKET_COVERAGE") {
            fs::create_dir_all(PathBuf::from(dir).join(format!("native-{}", prefix[0])))
                .expect("record native notification prefix");
        }
    }
}

/// A short output cannot receive a partial ID.
///
/// # Panics
///
/// Fails if the writer accepts a short buffer or touches a byte on error.
#[test]
fn native_writer_is_atomic() {
    let event = RemoteNotice::Lost(42);
    let mut buffer = [0xaa];
    assert_eq!(event.write_prefix(&mut []), Err(Error::Length));
    assert_eq!(event.write_prefix(&mut buffer), Err(Error::Length));
    assert_eq!(buffer, [0xaa]);
}

/// Native records never qualify as either UDP datagrams or connected control bodies.
///
/// # Panics
///
/// Fails if a transport accepts a local prefix or a padded diagnostic record.
#[test]
fn native_prefixes_are_not_network_messages() {
    for id in [0x1f, 0x20, 0x21] {
        let mut buffer = [0; 2048];
        buffer[0] = id;
        for bytes in [&buffer[..2], &buffer[..]] {
            assert!(matches!(
                Control::decode(bytes),
                Err(WireError::UnexpectedId)
            ));
            assert!(matches!(
                Datagram::decode(bytes),
                Err(WireError::UnexpectedId)
            ));
        }
    }
}
