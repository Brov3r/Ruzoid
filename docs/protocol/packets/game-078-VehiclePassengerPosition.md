# VehiclePassengerPosition

[Packet index](README.md) · Game ID 78 · `86 00 4e` · **Both directions**

## Reference layout

A passenger changes position. The server applies the position and relays it to other
clients.

i16 vehicle, i32 seat and UTF position name.

Build 42.23.0 sources include `PacketTypes.PacketType.VehiclePassengerPosition` and
`VehiclePassengerPositionPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
