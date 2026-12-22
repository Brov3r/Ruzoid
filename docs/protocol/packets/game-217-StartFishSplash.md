# StartFishSplash

[Packet index](README.md) | Game ID 217 | `86 00 d9`

## Build 42.23.0 reference layout

Both directions. Two i32 tile coordinates and f32 direction X and Y describe the splash. The server forwards the event to relevant peers other than the sender.

Source: `PacketTypes.PacketType.StartFishSplash` and `GameServer::receiveBigWaterSplash, GameClient::receiveBigWaterSplash`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
