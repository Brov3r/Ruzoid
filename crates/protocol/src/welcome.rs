//! Server channel initialization for the local player's welcome message.
//!
//! The client reads the welcome text from the public server options when
//! it processes its own player. These messages supply the channel it uses.
//!
//! # Examples
//!
//! ```
//! use protocol::welcome;
//! let [tabs, server, active, ready] = welcome::messages();
//! assert_eq!(tabs.len(), 64);
//! assert_eq!(server.len(), 56);
//! assert_eq!(active, [0x86, 1, 19, 0, 0]);
//! assert_eq!(ready, [0x86, 1, 21]);
//! ```

/// Main tab shared by the welcome channel and the initial tab selection.
const MAIN_TAB: i16 = 0;

/// Allocates one game envelope for `ordinal` with `size` bytes of total capacity.
fn envelope(ordinal: u16, size: usize) -> Vec<u8> {
    let mut packet = Vec::with_capacity(size);
    packet.push(0x86);
    packet.extend(ordinal.to_be_bytes());
    packet
}

/// Declares the two stock tab titles without granting administrator membership.
fn tabs() -> Vec<u8> {
    let mut packet = envelope(269, 64);
    packet.extend(2_i16.to_be_bytes());
    for (id, length, key) in [
        (1_i16, 26_i16, b"UI_chat_admin_tab_title_id".as_slice()),
        (MAIN_TAB, 25_i16, b"UI_chat_main_tab_title_id".as_slice()),
    ] {
        packet.extend(id.to_be_bytes());
        packet.extend(length.to_be_bytes());
        packet.extend(key);
    }
    packet
}

/// Builds the server channel membership with its captured font and display settings.
fn server_channel() -> Vec<u8> {
    let mut packet = envelope(270, 56);
    packet.extend(8_i32.to_be_bytes());
    packet.extend(MAIN_TAB.to_be_bytes());
    packet.extend(5_i32.to_be_bytes());
    packet.extend([1, 1]); // Custom settings and a unique channel.
    for component in [0.0_f32, 128.0 / 255.0, 1.0, 1.0] {
        packet.extend(component.to_be_bytes());
    }
    packet.extend(8_i16.to_be_bytes());
    packet.extend(b"Dialogue");
    // Of the ten flags in ChatSettings, only bold, colors and the title are enabled.
    packet.extend([1, 0, 0, 1, 0, 0, 0, 0, 0, 1]);
    packet.extend((-1.0_f32).to_be_bytes());
    packet.push(0); // No distinct zombie attraction range follows.
    packet
}

/// Returns four owned game envelopes in the order required for the local welcome.
///
/// Send the tab list, server membership, main tab activation and readiness
/// signal in that order before the local player reply. The bodies are shared
/// across accounts and contain no message text. See the [module example](crate::welcome).
pub fn messages() -> [Vec<u8>; 4] {
    let mut active = envelope(275, 5);
    active.extend(MAIN_TAB.to_be_bytes());
    [tabs(), server_channel(), active, envelope(277, 3)]
}
