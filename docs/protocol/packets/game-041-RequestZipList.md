# RequestZipList

[Packet index](README.md) · Game ID 41 · `86 00 29` · **Client → server**

Request terrain chunks and report checksums for cached copies.

A404, A485, A543, A587, A616 and A649 request 40, 35, 35, 20, 34 and 5
chunks before creation. B311–550 covers the same phase without creation.
`RequestZipListPacket` uses `86 00 29` and an i32 count, followed by
20 bytes per entry. Each contains i32 request number, chunk X, chunk Y,
then a CRC32 in an i64. Numbers use network order. These requests are
reliable unordered messages. The request number links the response back
to the pending chunk in `WorldStreamer`.

During initial streaming the server compares each requested chunk against
its saved data. Modified chunks can arrive as `SentChunk`. A matching
cached copy can be acknowledged by [NotRequiredInZip](game-042-NotRequiredInZip.md). Ruzoid answers
each entry with the original request number and `SameOnServer` for its
unedited base world. See `RequestZipListPacket` and `PlayerDownloadServer`.

**UNVERIFIED** — live streaming of modified chunks against Ruzoid.

[Fixture tests](../../../crates/protocol/tests/terrain.rs) · [Reference joins](README.md#evidence-and-units)
