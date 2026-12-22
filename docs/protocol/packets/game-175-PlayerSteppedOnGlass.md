# PlayerSteppedOnGlass

[Packet index](README.md) | Game ID 175 | `86 00 af`

## Build 42.23.0 reference layout

Client to server. ConnectionPlayer i16 identifies the local player stepping on glass. The server decides the consequence using footwear and world state.

Source: `PacketTypes.PacketType.PlayerSteppedOnGlass` and `PlayerSteppedOnGlassPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
