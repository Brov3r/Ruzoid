# PlayerHitSquare

[Packet index](README.md) | Game ID 153 | Nested strike

## Build 42.23.0 reference layout

Nested in either direction of [PlayerHit](game-152-PlayerHit.md). After the [shared player, weapon, hit list and tracer list](game-152-PlayerHit.md#shared-fields), the following target ends the strike. The target is a square (three f32 coordinates X, Y, Z in tiles). A swing with no object target uses this branch.

Source: `PacketTypes.PacketType.PlayerHitSquare` and `PlayerHitSquarePacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
