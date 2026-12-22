# AnimalDeath

[Packet index](README.md) · Game ID 64 · `86 00 40` · **Server → client**

## Reference layout

The server announces animal death. The client applies fatal damage and reconciles the
body.

Three f32 tile coordinates, i16 corpse ID and u8 type 4, victim and killer each i16 ID
plus u8 character type (0 unknown, 1 player, 2 zombie, 3 animal), f32 angle, front-fall
boolean, f32 reanimation time and i16 body index. Time units are UNVERIFIED. No player
inventory suffix.

Build 42.23.0 sources include `PacketTypes.PacketType.AnimalDeath` and
`DeadAnimalPacket`, with DeadCharacterPacket, CharacterID and ObjectIDShort. Multibyte
fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
