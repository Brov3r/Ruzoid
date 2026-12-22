# BurnCorpse

[Packet index](README.md#game-packets) · Game ID 92 · `86 00 5c` · **Client to server**

## Source-derived layout

The client requests burning a corpse. The server resolves both actors and can start a fire on
the corpse square within 1.8 horizontal tiles.

Fields after the three-byte envelope are big-endian.

i16 player slot, i16 corpse object ID and u8 object type 4.

Build 42.23.0 sources include `PacketTypes.PacketType.BurnCorpse`, `BurnCorpsePacket`,
`ObjectIDShort.save, ObjectIDType.DeadBody`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
