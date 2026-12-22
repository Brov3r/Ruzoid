# SyncCompost

[Packet index](README.md) | Game ID 207 | `86 00 cf`

## Build 42.23.0 reference layout

Both directions. Three i32 tile coordinates followed by f32 compost level. The receiver updates the compost object on the square.

Source: `PacketTypes.PacketType.SyncCompost` and `GameServer::receiveSyncCompost, GameClient::receiveSyncCompost`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
