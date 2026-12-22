# VehicleCollide

[Packet index](README.md) · Game ID 77 · `86 00 4d` · **Client → server**

## Reference layout

A client reports a collision-state change. The server updates vehicle collision
authorization.

i16 vehicle, i16 player online ID and collision boolean.

Build 42.23.0 sources include `PacketTypes.PacketType.VehicleCollide` and
`VehicleCollidePacket`, with OnlinePlayer. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
