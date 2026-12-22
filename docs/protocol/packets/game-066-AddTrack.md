# AddTrack

[Packet index](README.md) · Game ID 66 · `86 00 42` · **Server → client**

## Reference layout

The server places a track. The client adds it to the loaded square.

The target is i32 X/Y and i8 Z in tiles, followed by the track. A track carries UTF
animal and track type, i32 tile X/Y, direction-present boolean and optional i32
direction ordinal, i64 game calendar milliseconds and an added-to-world boolean.

Build 42.23.0 sources include `PacketTypes.PacketType.AddTrack` and `AddTrackPacket`,
with AnimalTracks.save. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
