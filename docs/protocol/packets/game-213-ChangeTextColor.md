# ChangeTextColor

[Packet index](README.md) | Game ID 213 | `86 00 d5`

## Build 42.23.0 reference layout

Both directions. An i16 player reference and three f32 color components (red, green and blue) set speech color. The server resolves a local index and relays the online ID to other clients.

Source: `PacketTypes.PacketType.ChangeTextColor` and `GameServer::receiveChangeTextColor, GameClient::receiveChangeTextColor`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
