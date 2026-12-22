# ManageAnimalTrackOnWorldMap

[Packet index](README.md#two-player-observations) · Game ID 67 · `86 00 43` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 1 | 44 | 1 | R | 40659 | 40659 |

Reference: `PacketTypes.PacketType.ManageAnimalTrackOnWorldMap` and `ManageAnimalTrackOnWorldMapPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Update a tracked animal on the world map. A boolean selects addition or removal. Addition uses serialized tracks. Removal identifies a position by i32 X and Y. The client changes its track overlay.

**UNVERIFIED** — Nested tracks format and the unobserved branch.

## Reference layout

The server adds or removes a map track. The client updates its track collection.

A boolean selects addition (true) with a track or removal (false) with i32 tile X/Y. A
track carries UTF animal and track type, i32 tile X/Y, direction-present boolean and
optional i32 direction ordinal, i64 game calendar milliseconds and an added-to-world
boolean.

Build 42.23.0 sources include `PacketTypes.PacketType.ManageAnimalTrackOnWorldMap` and
`ManageAnimalTrackOnWorldMapPacket`, with AnimalTracks.save. Multibyte fields are
big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
