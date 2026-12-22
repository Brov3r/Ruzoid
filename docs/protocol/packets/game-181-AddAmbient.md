# AddAmbient

[Packet index](README.md) | Game ID 181 | `86 00 b5`

## Build 42.23.0 reference layout

Server to client. UTF ambient name, i32 X and Y in tiles, i32 radius and f32 volume. The client adds the ambient source to its stream manager.

Source: `PacketTypes.PacketType.AddAmbient` and `GameClient::receiveAddAmbient`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
