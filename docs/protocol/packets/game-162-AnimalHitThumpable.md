# AnimalHitThumpable

[Packet index](README.md) | Game ID 162 | `86 00 a2`

## Build 42.23.0 reference layout

Server to client. An i16 animal ID precedes three f32 tile coordinates and an i32 object index. The receiver locates the struck object on that square.

Source: `PacketTypes.PacketType.AnimalHitThumpable` and `AnimalHitThumpablePacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
