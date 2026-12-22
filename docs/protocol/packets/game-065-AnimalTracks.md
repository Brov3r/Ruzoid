# AnimalTracks

[Packet index](README.md) · Game ID 65 · `86 00 41` · **Both directions**

## Reference layout

A client searches for nearby tracks. The server locates tracks and replies. The client
locates the square and raises OnAnimalTracks.

i16 player. Server replies append a track. A track carries UTF animal and track type,
i32 tile X/Y, direction-present boolean and optional i32 direction ordinal, i64 game
calendar milliseconds and an added-to-world boolean. The reference codec only accepts
tracks without a trailing item ID. Distinguishing item tracks requires the definition
and remains UNVERIFIED.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.AnimalTracks` and
`AnimalTracksPacket`, with AnimalTracks.save and AnimalTracks.isItem. Multibyte fields
are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
