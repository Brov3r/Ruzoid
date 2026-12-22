# ReloadOptions

[Packet index](README.md#two-player-observations) · Game ID 114 · `86 00 72` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 4 | 4019 | 1 | R | 43485 | 43787 |

Reference: `PacketTypes.PacketType.ReloadOptions` and `ReloadOptionsPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Refresh public server options. The server writes the number of public options as i32 followed by UTF key and UTF value pairs. The client refreshes public settings. Private credentials are outside this format.

**UNVERIFIED** — Every option's runtime effect and error handling.

## Source-derived layout

The server publishes a settings reload. The client updates the options and refreshes player
display names.

Fields after the three-byte envelope are big-endian.

i32 count followed by UTF public option name and UTF value pairs. The local count limit is 1024.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.ReloadOptions`, `ReloadOptionsPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
