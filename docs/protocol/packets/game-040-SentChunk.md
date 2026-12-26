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

The server returns the saved chunk for one outstanding entry in a
[chunk request](game-041-RequestZipList.md). The request number identifies
the chunk. The response carries no coordinates. This split is independent
of RakNet fragmentation. A [cache response](game-042-NotRequiredInZip.md)
can resolve the request without sending any file.

## Reference layout

All multibyte values use big-endian order. Offsets include the game envelope.

| Offset | Field | Meaning |
| ---: | --- | --- |
| 0 | `86 00 28` | Game ID 40 |
| 3 | i32 request | Pending entry number from ID 41 |
| 7 | i32 parts | Ceiling of compressed file bytes divided by 1,000 |
| 11 | i32 index | Zero-based part number, strictly below parts |
| 15 | i32 file bytes | Positive length of the complete zlib stream |
| 19 | i32 offset | Byte position in that stream, 1,000 times index |
| 23 | i32 count | Smaller of 1,000 and file bytes remaining at offset |
| 27 | count bytes | Exactly one slice of the compressed stream |

`SentChunkPacket.setChunk/write` defines the split. `GameClient` dispatches
the message to `WorldStreamer.receiveChunkPart`. It matches the pending request,
copies the slice at its offset and marks its index received. A duplicate
index cannot complete a missing part. Unknown requests are ignored.
`ChunkRequest.isReceived` requires all indices before retiring the request.
`WorldStreamer.loadReceivedChunks/decompress` inflates one complete zlib
stream for the chunk. A data format error queues another request. There
is no per-part game acknowledgement.

## Inflated save header

Offsets restart at zero after inflation. The zlib stream has its own Adler-32
trailer. The following header belongs to the inflated file.

| Offset | Field | Meaning |
| ---: | --- | --- |
| 0 | u8 debug | Debug serialization flag, zero in this build's saves |
| 1 | i32 version | World save version, 253 for Build 42.23.0 |
| 5 | i32 length | Total inflated bytes including this 17-byte header |
| 9 | i64 checksum | Unsigned CRC-32 value in the low 32 bits, upper bits zero |
| 17 | remaining bytes | Save data covered by the CRC-32 |

`IsoChunk.Save` finalizes the length and CRC after writing the save.
`IsoChunk.validateByteBufferHeader` requires at least 17 bytes, an exact
length and a CRC-32 over bytes from offset 17 through the end.
The load path also rejects versions above 253. Its
`SanityCheck.checkLength/checkCRC` throws on mismatches. The separate
checksum in ID 41 describes the client's cached copy. It is not a field
of ID 40.

## Local reference check

The Build 42.23.0 run `reference-130053` had two ID 41 lists at frames
1256 and 1308. Entries 450 through 479 all reported zero cache checksums.
Frames 1259–1328 carried 37 complete ID 40 messages. Grouping by request
and checking every offset, length and index yielded 24 single-part,
five two-part and one three-part file. For example, request 465 had
1,000 and 158 bytes in frame 1310. It inflated to 3,117 bytes.

An offline check in memory consumed exactly one zlib stream per file,
verified each Adler-32 trailer and checked the independent header
length and CRC-32 above. All 30 checks passed with debug zero and
version 253. Compressed sizes ranged from 400 to 2,303 bytes, inflated
sizes from 1,494 to 8,525 bytes. These are sample sizes only.

The final pass grouped 2,732 envelopes into 2,061 complete requests
with one through seven parts. All passed the same stream, Adler-32,
header and CRC-32 checks. The compressed inputs totaled 2,034,146 bytes
(396–6,555 per file), yielding 6,332,141 bytes (1,494–19,530 per file).
The 30 examples above are a subset.

The [fixture test](../../../crates/protocol/tests/terrain_observed.rs)
uses the original 27-byte header for part 1 of request 465. All 158 payload
bytes were replaced with zeros. It checks framing only. No chunk data or
save files are distributed. The reference codec does not inflate files.

**UNVERIFIED** — Complete save semantics after byte 16, generation of
modified chunks by Ruzoid and durable application on a stock client.
