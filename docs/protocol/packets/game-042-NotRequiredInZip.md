# NotRequiredInZip

[Packet index](README.md) · Game ID 42 · `86 00 2a` · **Server → client**

Resolve pending chunk requests without transferring chunk contents.

For each [RequestZipList](game-041-RequestZipList.md) entry that needs no download the server can report
the original request number and a cache decision. After the game header
an i32 count precedes that many pairs of i32 number and u8 result.

The reference world sends modified chunks with `SentChunk`. A separate
local experiment against stock 42.23.0 requested a chunk and then requested
it again with its computed CRC. The stock server replied
`86 00 2a 00 00 00 01 00 00 00 03 01`. The count was one, the request
number three and the last byte `SameOnServer`. `PlayerDownloadServer`
writes a count and pairs of i32 request number and result byte.
`WorldStreamer.receiveNotRequired` processes the entire list.
`SameOnServer` preserves the local cache. `None` marks a stale cached
chunk for removal when the server has no saved version. With no override
and no cached bytes `IsoChunk.LoadOrCreate` reads the local base map.
Ruzoid has no chunk edits yet. It signals unchanged base terrain for a
fresh client and does not transmit a fabricated saved chunk.

**UNVERIFIED** — the `None` result on the wire and live cache reconciliation in edited worlds.

[Fixture tests](../../../crates/protocol/tests/terrain.rs) · [Reference joins](README.md#evidence-and-units)
