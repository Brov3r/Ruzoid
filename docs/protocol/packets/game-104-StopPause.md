# StopPause

[Packet index](README.md#game-packets) · Game ID 104 · `86 00 68` · **Server to client**

## Source-derived layout

The server marks completion of saving. The client leaves the paused state and raises the
finish-saving event.

Fields after the three-byte envelope are big-endian.

No payload after the envelope.

Build 42.23.0 sources include `PacketTypes.PacketType.StopPause`, `StopPausePacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
