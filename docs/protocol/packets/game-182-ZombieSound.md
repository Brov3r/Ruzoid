# ZombieSound

[Packet index](README.md) | Game ID 182 | `86 00 b6`

## Build 42.23.0 reference layout

Server to client. An i16 zombie ID and a byte sound selector request a sound on a known zombie.

Source: `PacketTypes.PacketType.ZombieSound` and `GameClient::receiveZombieSound`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
