# ServerMap

[Packet index](README.md#two-player-observations) · Game ID 39 · `86 00 27` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 24 | 26 | 1 | RO-4 | 448 | 10687 |
| N | Server | 7 | 26 | 1 | RO-4 | 4124 | 5834 |

Reference: `PacketTypes.PacketType.ServerMap` and `ServerMapPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report server map loading. N4124 starts with local slot 0, i32 center X and Y and byte width 13. Nine loading flags precede a zero i32 corrupt-chunk count. These flags describe loaded server cells.

`ServerMapPacket` writes flags by row with X varying first. Ruzoid keeps
this nine-flag list in wire order. N4124 has no loaded cells, M507 has
two and N4261 has six. All 31 M/N records use the primary slot and width
13. Ruzoid validates each flag and the exact 26-byte length.

`ClientServerMap` groups eight chunks per side into a 64-tile cell.
For a width of 13 chunks, start six chunks before the center chunk
on each axis and find the containing cell. The three-by-three array
starts there. A client with no matching loaded cell treats the requested
chunk as unavailable. A corrupt chunk also counts as unavailable.
The reference sends updates when the covered cell range or load state
changes. A nonzero corrupt list would follow the count as i32 values,
each packing the chunk X and Y coordinates in the upper and lower halves.

**UNVERIFIED** — Other widths and nonzero corrupt lists on the wire,
and which cells a Ruzoid world can truthfully advertise as loaded.
