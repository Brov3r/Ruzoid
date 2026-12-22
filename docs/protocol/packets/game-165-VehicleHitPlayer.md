# VehicleHitPlayer

[Packet index](README.md) | Game ID 165 | `86 00 a5`

## Build 42.23.0 reference layout

Both directions. Player driver record, i16 vehicle ID, player target, vehicle damage and fall. Server checks the target, collision and safety rules before relay.

See the [shared hit and object fields](game-152-PlayerHit.md#shared-fields).

Source: `PacketTypes.PacketType.VehicleHitPlayer` and `VehicleHitPlayerPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
