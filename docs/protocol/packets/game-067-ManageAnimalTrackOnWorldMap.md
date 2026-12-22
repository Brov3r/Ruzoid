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
