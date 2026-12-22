# VehicleHitAnimal

[Packet index](README.md) | Game ID 166 | `86 00 a6`

## Build 42.23.0 reference layout

Client to server. Player driver record, i16 vehicle ID, i16 animal target ID and vehicle damage. The server resolves the animal and vehicle before impact processing.

See the [shared hit and object fields](game-152-PlayerHit.md#shared-fields).

Source: `PacketTypes.PacketType.VehicleHitAnimal` and `VehicleHitAnimalPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
