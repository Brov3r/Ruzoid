# SyncThumpable

[Packet index](README.md) | Game ID 196 | `86 00 c4`

## Build 42.23.0 reference layout

Both directions. A NetObject locator (tag 1, i16 object index, i32 X and Y, i8 floor) precedes i32 lock code, boolean padlock and i32 key ID. The receiver resolves a lockable object before updating its lock.

Source: `PacketTypes.PacketType.SyncThumpable` and `SyncThumpablePacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
