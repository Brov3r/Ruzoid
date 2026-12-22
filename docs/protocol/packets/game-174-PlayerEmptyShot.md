# PlayerEmptyShot

[Packet index](README.md) | Game ID 174 | `86 00 ae`

## Build 42.23.0 reference layout

Both directions. ConnectionPlayer i16 identifies the shooter. The receiver resolves the player for an empty shot, without transferring ammunition.

Source: `PacketTypes.PacketType.PlayerEmptyShot` and `PlayerEmptyShotPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
