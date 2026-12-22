# VehicleTowingAttach

[Packet index](README.md) · Game ID 73 · `86 00 49` · **Server → client**

## Reference layout

The server connects two vehicles for towing. The client records their relationship and
attaches loaded vehicles.

i16 towing and towed vehicle IDs, then their two UTF attachment names.

Build 42.23.0 sources include `PacketTypes.PacketType.VehicleTowingAttach` and
`VehicleTowingAttachPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
