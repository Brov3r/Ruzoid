# VehicleSoundRemoveVehicle

[Packet index](README.md) · Game ID 85 · `86 00 55` · **Server → client**

## Reference layout

The server retires a sound source. The client sound manager removes it, including during
loading.

i16 vehicle ID.

Build 42.23.0 sources include `PacketTypes.PacketType.VehicleSoundRemoveVehicle` and
`RemoveVehiclePacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
