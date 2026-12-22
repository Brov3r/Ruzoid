# SentChunk

[Packet index](README.md#two-player-observations) · Game ID 40 · `86 00 28` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 1258 | 28–1027 | 335 | R | 109 | 11008 |
| N | Server | 711 | 28–1027 | 275 | R | 3373 | 47696 |

Reference: `PacketTypes.PacketType.SentChunk` and `SentChunkPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Return a requested map chunk in numbered pieces. Six i32 values give the request number, part count, part index, total file bytes, byte offset and part size. Payload bytes follow. The client reconstructs the file for the pending [chunk request](game-041-RequestZipList.md). This split is independent of RakNet fragmentation.

**UNVERIFIED** — Complete chunk contents, checksums and durable map application.

## Reference layout

The server slices a compressed map file for an outstanding request. The client
reassembles the file independently of transport fragments.

Six i32 values identify request, total part count, zero-based index, total compressed
bytes, byte offset and part size. Offset is index times 1000. Parts carry 1000 bytes
except the final remainder. The codec reads only the declared part and does not inflate
it.

Build 42.23.0 sources include `PacketTypes.PacketType.SentChunk` and `SentChunkPacket`,
with GameClient and WorldStreamer. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
