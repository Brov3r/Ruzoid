# Kicked

[Packet index](README.md#game-packets) · Game ID 115 · `86 00 73` · **Server to client**

## Source-derived layout

The server removes a client. The loading client reports connection failure and an in-game client
can display the translated reason. Both disconnect.

Fields after the three-byte envelope are big-endian.

UTF localized description key and UTF reason (possibly empty).

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.Kicked`, `KickedPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
