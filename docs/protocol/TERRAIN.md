# Initial terrain and the end of the loading queue

The two direct 42.23.0 joins show A363/B289 requesting the complete indoor
region state (`86 00 c2`), followed by radio, fishing and the exploration
overlay. The region request has no arguments. A fresh world has no modified
indoor regions. Ruzoid advertises DoLuaChecksum=false because it has no
server Lua runtime or matching script set. In `IsoWorld.init` this option
controls the pre-map checksum exchange observed at A351/B285.

A404, A485, A543, A587, A616 and A649 request 40, 35, 35, 20, 34 and 5
chunks before creation. B311–550 covers the same phase without creation.
`RequestZipListPacket` uses `86 00 29` and an i32 count, followed by
20 bytes per entry. Each contains i32 request number, chunk X, chunk Y,
then a CRC32 in an i64. Numbers use network order. These requests are
reliable unordered messages. The request number links the response back
to the pending chunk in `WorldStreamer`.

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

A680 and B575 send `86 00 03` with an i64 elapsed loading time in
milliseconds. A682 and B576 acknowledge with the same prefix and zero
i64. These are ordered channel-zero records. `LoginQueueDonePacket`
moves the client out of loading. PlayerConnect and simulation follow
separately. **UNVERIFIED** — live terrain changes and cache reconciliation
with modified worlds.
