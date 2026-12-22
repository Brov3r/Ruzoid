# AddXPMultiplier

[Packet index](README.md) · Game ID 20 · `86 00 14` · **Server → client**

## Reference layout

The server grants a perk multiplier. The client applies it to a living target's XP
calculation.

i16 player, i8 perk index, f32 factor, i32 minimum and maximum levels.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.AddXPMultiplier` and
`AddXPMultiplierPacket`, with Perk. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
