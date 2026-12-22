# PlayerHitAnimal

[Packet index](README.md) | Game ID 158 | Nested strike

## Build 42.23.0 reference layout

Nested in either direction of [PlayerHit](game-152-PlayerHit.md). After the [shared player, weapon, hit list and tracer list](game-152-PlayerHit.md#shared-fields), the following target ends the strike. An i16 animal ID identifies the animal to resolve before applying the hit.

Source: `PacketTypes.PacketType.PlayerHitAnimal` and `PlayerHitAnimalPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
