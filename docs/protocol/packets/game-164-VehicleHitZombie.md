# VehicleHitZombie

[Packet index](README.md) | Game ID 164 | `86 00 a4`

## Build 42.23.0 reference layout

Both directions. Player driver record, i16 vehicle ID, zombie target, vehicle damage and fall. Resolve vehicle and zombie before collision handling.

See the [shared hit and object fields](game-152-PlayerHit.md#shared-fields).

Source: `PacketTypes.PacketType.VehicleHitZombie` and `VehicleHitZombiePacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
