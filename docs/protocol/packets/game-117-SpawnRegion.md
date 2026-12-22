# SpawnRegion

[Packet index](README.md) · Game ID 117 · `86 00 75` · **Server → client**

Supply a named spawn region and its profession-specific starting positions.

After [Login](game-001-Login.md) succeeds, `GameClient.receiveSpawnRegion` loads each
table into the client’s region list at the supplied index. The editor uses
these choices before the player submits [CreatePlayer](game-005-CreatePlayer.md).

Reassembly in joins A (frames 21–72) and B (23–74) gives the same four
reliable unordered messages, each split into twelve transport fragments.
Each game body is `86 00 75`, a one-based i32 region index, then the table
itself. There is no game-level table length or outer type tag.

| Index | Name | Bytes after the index |
| --- | --- | ---: |
| 1 | Muldraugh, KY | 16771 |
| 2 | West Point, KY | 16711 |
| 3 | Rosewood, KY | 16707 |
| 4 | Riverside, KY | 16771 |

`GameServer.receiveClientConnect` and `KahluaTableImpl.save` explain the
shape. Each table starts with an i32 pair count. Both keys and values have
a tag byte, then a payload. Tag 0 carries UTF, 1 carries f64, 2 carries a
nested table and 3 carries a boolean byte. The root contains `name`, `file`
(`media/maps/<name>/spawnpoints.lua`) and `points`. Each of the 25 profession
names maps to an array keyed by consecutive f64 values starting at one.
Each entry contains `posX`, `posY`, `posZ` in that order, all f64.
The map scripts concatenate named point lists. A repeated profession key
replaces its value in place. The lengths above describe these maps only.

`MapSpawnSelect.fillList` takes the title and description from the installed
map returned by `getMapInfo(region.name)`. An unknown region gets an empty
description. Sending a description in the region table has no stock UI
effect.

The four maps matched all 1,046 positions in the
[reference comparison](game-043-RequestData.md#generated-world-verification-on-2026-12-22).
**UNVERIFIED** — modded tables and the effect of custom points on the stock spawn menu.

[Fixture tests](../../../crates/protocol/tests/login.rs) · [Reference joins](README.md#evidence-and-units) · [World fields](../../../crates/protocol/tests/world.rs)
