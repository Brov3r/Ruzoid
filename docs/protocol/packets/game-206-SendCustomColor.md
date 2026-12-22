# SendCustomColor

[Packet index](README.md) | Game ID 206 | `86 00 ce`

## Build 42.23.0 reference layout

Server to client. Four i32 values identify square X, Y, Z and object index. Four f32 values carry red, green, blue and alpha. The client applies the color to the selected object.

Source: `PacketTypes.PacketType.SendCustomColor` and `CustomColorPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
