# VehicleTowingDetach

[Packet index](README.md) · Game ID 74 · `86 00 4a` · **Server → client**

## Reference layout

The server detaches a towing pair. The client removes the relationship and disconnects
the vehicles.

i16 towing and towed vehicle IDs.

Build 42.23.0 sources include `PacketTypes.PacketType.VehicleTowingDetach` and
`VehicleTowingDetachPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
