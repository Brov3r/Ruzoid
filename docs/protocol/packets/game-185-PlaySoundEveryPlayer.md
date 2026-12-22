# PlaySoundEveryPlayer

[Packet index](README.md) | Game ID 185 | `86 00 b9`

## Build 42.23.0 reference layout

Server to client. UTF event name and i32 X, Y, Z in tiles. Each client resolves the event description before playing it.

Source: `PacketTypes.PacketType.PlaySoundEveryPlayer` and `GameClient::receivePlaySoundEveryPlayer`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
