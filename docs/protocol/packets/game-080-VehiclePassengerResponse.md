# VehiclePassengerResponse

[Packet index](README.md) · Game ID 80 · `86 00 50` · **Server → client**

## Reference layout

The server forwards passenger area information to a driver. The client tracks which
chunks the passenger has loaded.

i16 vehicle, i32 seat, i32 chunk X/Y and i64 loaded mask. Bit mapping remains
UNVERIFIED.

Build 42.23.0 sources include `PacketTypes.PacketType.VehiclePassengerResponse` and
`VehiclePassengerResponsePacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
