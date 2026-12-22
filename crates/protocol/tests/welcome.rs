//! Public server-channel initialization bodies from A696 and B586.
mod coverage;

use protocol::welcome;

/// Checks the four welcome prerequisites in client initialization order.
///
/// # Panics
///
/// Fails on any difference from the captured headers, settings, tab IDs or lengths.
#[test]
fn server_channel_before_local_player() {
    let expected: [&[u8]; 4] = [
        include_bytes!("fixtures/welcome-tabs.bin"),
        include_bytes!("fixtures/welcome-server.bin"),
        include_bytes!("fixtures/welcome-tab.bin"),
        include_bytes!("fixtures/welcome-ready.bin"),
    ];
    for (packet, body) in welcome::messages().into_iter().zip(expected) {
        assert_eq!(packet, body);
        coverage::record(body);
    }
}
