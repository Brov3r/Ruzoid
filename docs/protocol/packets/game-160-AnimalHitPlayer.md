# AnimalHitPlayer

[Packet index](README.md) | Game ID 160 | `86 00 a0`

## Build 42.23.0 reference layout

Server to client. An i16 attacking animal ID precedes a player target record, a boolean to ignore damage and f32 damage. The client resolves both participants for the reaction.

See the [shared hit and object fields](game-152-PlayerHit.md#shared-fields).

Source: `PacketTypes.PacketType.AnimalHitPlayer` and `AnimalHitPlayerPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
