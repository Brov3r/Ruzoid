# Helicopter

[Packet index](README.md#game-packets) · Game ID 88 · `86 00 58` · **Server to client**

## Source-derived layout

The server reports helicopter movement or activity. The client updates the helicopter in its
current world.

Fields after the three-byte envelope are big-endian.

f32 X and Y in world tiles, then bool active.

Build 42.23.0 sources include `PacketTypes.PacketType.Helicopter`, `HelicopterPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
