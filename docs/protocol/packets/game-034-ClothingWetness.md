# ClothingWetness

[Packet index](README.md) · Game ID 34 · `86 00 22` · **Server → client**

## Reference layout

The server synchronizes wet clothing. The client looks up each listed inventory instance
and updates clothing wetness.

i16 player and u8 count, followed by i32 item instance and f32 wetness per entry.
Wetness scaling is UNVERIFIED.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.ClothingWetness` and
`ClothingWetnessPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
