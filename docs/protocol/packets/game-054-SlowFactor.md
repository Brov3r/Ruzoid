# SlowFactor

[Packet index](README.md) · Game ID 54 · `86 00 36` · **Server → client**

## Reference layout

The server slows a player. A living client target applies both timer and factor.

i16 player, f32 slow timer and f32 factor. Timer units are UNVERIFIED.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.SlowFactor` and
`SlowFactorPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
