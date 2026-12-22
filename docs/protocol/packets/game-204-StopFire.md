# StopFire

[Packet index](README.md) | Game ID 204 | `86 00 cc`

## Build 42.23.0 reference layout

Both directions. A byte selects a square (0, f32 X Y Z), ConnectionPlayer (1, i16) or zombie (2, zombie record). The receiver extinguishes the specified target. Server-side target validation is still required.

See the [shared hit and object fields](game-152-PlayerHit.md#shared-fields).

Source: `PacketTypes.PacketType.StopFire` and `StopFirePacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
