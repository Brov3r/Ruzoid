# SetMultiplier

[Packet index](README.md#game-packets) · Game ID 101 · `86 00 65` · **Server to client**

## Source-derived layout

The server reports its time scale. The client sets the local game-time multiplier.

Fields after the three-byte envelope are big-endian.

f32 game-time multiplier, a dimensionless scale.

Build 42.23.0 sources include `PacketTypes.PacketType.SetMultiplier`, `SetMultiplierPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
