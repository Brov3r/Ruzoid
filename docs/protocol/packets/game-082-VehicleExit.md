# VehicleExit

[Packet index](README.md) · Game ID 82 · `86 00 52` · **Both directions**

## Reference layout

A client requests to exit. The server updates occupancy and driver authorization as
needed. Receiving clients synchronize seats.

i16 vehicle and i16 player, then i32 source seat index.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.VehicleExit` and
`VehicleExitPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
