# IsoRegionClientRequestFullUpdate

[Packet index](README.md) · Game ID 194 · `86 00 c2` · **Client → server**

Request the full indoor region state during map initialization.

The two direct 42.23.0 joins show A363/B289 requesting the complete indoor
region state (`86 00 c2`), followed by radio, fishing and the exploration
overlay. The region request has no arguments. A fresh world has no modified
indoor regions. Ruzoid advertises DoLuaChecksum=false because it has no
server Lua runtime or matching script set. In `IsoWorld.init` this option
controls the pre-map checksum exchange observed at A351/B285.

The complete reliable unordered request is the three-byte envelope.
`GameServer.receiveIsoRegionClientRequestFullUpdate` forwards the request
to `IsoRegions.receiveClientRequestFullDataChunks`. Ruzoid sends no reply
for its empty region set. The next observed request is [RadioServerData](game-294-RadioServerData.md).

**UNVERIFIED** — the response when the server has modified indoor regions.

[Fixture tests](../../../crates/protocol/tests/terrain.rs) · [Reference joins](README.md#evidence-and-units)
