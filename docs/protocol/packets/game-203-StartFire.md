# StartFire

[Packet index](README.md) | Game ID 203 | `86 00 cb`

## Build 42.23.0 reference layout

Server to client. Three f32 tile coordinates, i32 fire energy, boolean ignition, i32 lifetime, boolean smoke, i32 spread delay and i32 particle count. The server supplies the final two values to clients creating the local fire.

Source: `PacketTypes.PacketType.StartFire` and `StartFirePacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
