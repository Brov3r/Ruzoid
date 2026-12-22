# StartPause

[Packet index](README.md#game-packets) · Game ID 103 · `86 00 67` · **Server to client**

## Source-derived layout

The server marks the start of saving. The client enters a paused state and raises the
start-saving event.

Fields after the three-byte envelope are big-endian.

No payload after the envelope.

Build 42.23.0 sources include `PacketTypes.PacketType.StartPause`, `StartPausePacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
