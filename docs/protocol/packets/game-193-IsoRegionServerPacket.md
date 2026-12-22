# IsoRegionServerPacket

[Packet index](README.md#two-player-observations) · Game ID 193 · `86 00 c1` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 2 | 9839 | 1 | R | 470 | 2463 |
| N | Server | 1 | 9839 | 1 | R | 3290 | 3290 |

Reference: `PacketTypes.PacketType.IsoRegionServerPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Distribute region updates. The receiver hands the region buffer to the iso-region subsystem. Its chunk representation is distinct from the map file transfer.

**UNVERIFIED** — Nested region representation, revision reconciliation and invalidation.
