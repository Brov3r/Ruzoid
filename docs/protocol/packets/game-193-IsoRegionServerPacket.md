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

## Build 42.23.0 reference layout

Server to client. An i64 server timestamp precedes an i32 total byte count including itself and i32 chunk count. Each chunk has i32 byte size including itself, i32 version 253, i32 X and Y chunk indices, then a size-prefixed block. Its i32 size includes itself, i32 highest floor, i32 byte count and 64 flag bytes per level from zero through that floor. IsoRegionWorker queues the updates for region recalculation. JobChunkUpdate and DataChunk define both length boundaries.

Source: `PacketTypes.PacketType.IsoRegionServerPacket` and `GameClient::receiveIsoRegionServerPacket`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
