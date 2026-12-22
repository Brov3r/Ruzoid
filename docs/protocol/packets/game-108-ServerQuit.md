# ServerQuit

[Packet index](README.md#game-packets) · Game ID 108 · `86 00 6c` · **Server to client**

## Source-derived layout

The server announces orderly shutdown. The client marks itself disconnected and records a
shutdown reason.

Fields after the three-byte envelope are big-endian.

No payload after the envelope.

Build 42.23.0 sources include `PacketTypes.PacketType.ServerQuit`, `ServerQuitPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
