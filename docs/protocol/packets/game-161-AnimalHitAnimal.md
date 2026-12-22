# AnimalHitAnimal

[Packet index](README.md) | Game ID 161 | `86 00 a1`

## Build 42.23.0 reference layout

Server to client. Two i16 animal IDs (attacker then target), boolean ignore damage, f32 damage. The client resolves both animals and applies the reported reaction.

Source: `PacketTypes.PacketType.AnimalHitAnimal` and `AnimalHitAnimalPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
