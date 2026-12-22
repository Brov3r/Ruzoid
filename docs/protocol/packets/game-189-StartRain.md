# StartRain

[Packet index](README.md) | Game ID 189 | `86 00 bd`

## Build 42.23.0 reference layout

Server to client. Two i32 rain randomization bounds (minimum then maximum) and f32 desired intensity start rain on the recipient.

Source: `PacketTypes.PacketType.StartRain` and `GameClient::receiveStartRain`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
