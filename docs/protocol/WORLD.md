# World setup on Build 42.23.0

This covers the dedicated, unmodified no-Steam client after [Login](LOGIN.md).
Offsets below are decimal, half-open and relative to the reassembled game body
or the unframed details block as indicated. Multi-byte numbers use big endian.
UTF is a nonnegative signed 16-bit byte count followed by UTF-8 bytes.

## SpawnRegion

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

## ConnectionDetails

A73–204 and B76–206 each contain 131 reliable unordered RequestData
messages. `86 00 2b 03 00` precedes i32 total byte count, i32 offset,
i32 part length and the part. Offsets advance by 1024, the last part has
273 bytes. `RequestDataManager.sendData` pauses at 204800 bytes. Ruzoid
limits the block to a single such window. A206 and B208 contain only the
five-byte prefix in the reverse direction. Its purpose remains **UNVERIFIED**.
It does not release transport credit or select a part to resend.

`network.ConnectionDetails.write` and `gameStates.ConnectToServerState`
agree on the following order. Offsets reflect the two reference worlds.

| Bytes | Data |
| --- | --- |
| 0–7 | Coop flag 0, i32 capacity 32, host flag 0, u8 connection slot 0 (first player ID divided by four) |
| 7–59 | `Role.send` with UTF user and description, f32 RGBA (0.9, 0.9, 0.9, 1), i32 position 2000, capability count 1, ordinal 1, read-only flag 1 |
| 59–78 | UTF map, i32 mod count 0. Steam Workshop section absent |
| 78–90 | Three i32 start coordinates (10745, 9412, 0) |
| 90–4104 | i32 count 138 and sorted public UTF name/value pairs |
| 4104–11193 | `SAND`, i32 world version 253, i32 settings version 6, i32 count 269, UTF pairs and UTF preset Apocalypse |
| 11193–11447 | `GameTime.save` fields and a present Kahlua table |
| 11447–11595 | `ErosionConfig.save` |
| 11595–11777 | `SGlobalObjects.saveInitialStateForClient` |
| 11777–11824 | i32 reset ID, UTF poisonous berry and mushroom types |
| 11824–133393 | i32 length 121565, dictionary and UTF `DICTIONARY_PACKET_END` included in that length |

The time fields are f32 multiplier, i32 nights survived and target zombies,
f32 previous and current hours, i32 zero-based day and month, i32 year,
two zero f32 values, zero i32 and one presence byte. The table contains
`dynamicRadio` with channel 1 (name, frequency, category, UUID, registration
flag and airtime multiplier) and `lastWipe` in Unix seconds.

Erosion carries twelve i32 seeds, i32 tick unit, ticks, erosion ticks and
epoch, then i32 latitude, maximum and minimum temperatures, temperature
difference and season lag, f32 noon, three i32 season seeds and twelve
f32 monthly rainfall values. The global list has a byte count and five UTF
names (campfire, farming, feedingTrough, trap, rainbarrel), each followed by
a presence byte and a network table. Each table has an empty `_objects`
table. Farming also has numeric `hoursElapsed` before it.

Exactly seven bytes differ. In `dynamicRadio[1].freq` bytes 11331–11332
change the value from 96400 to 103200. In `lastWipe` bytes 11443–11444
change 1797880177 to 1797880582. Byte 11502 changes the erosion
`ticks` field from 0 to 1. Bytes 11800 and 11823 change BerryGeneric3 to
BerryGeneric2 and MushroomGeneric1 to MushroomGeneric6.

### Vanilla dictionary version 1

`world.DictionaryData`, `DictionaryInfo`, `StringDictionary` and
`ScriptsDictionary` describe the 121542-byte body. The file format of a
clean save has the same schema. The network wrapper adds a length and
end marker. The wire metadata consists of names, registry order and versions of
registered scripts. It contains no character or map chunks.

* i32 version 1, i16 next info ID 5312, byte next object ID 46, i32 next
  sprite ID 0. Two i32-counted UTF lists contain `pz-vanilla` and `Base`.
* Separate i32-counted lists of 5093 items and 219 entities share an ID
  space. Records carry i16 ID, byte module index 0, UTF short name and
  flags 2 (vanilla). Map iteration order can differ from ID order.
* 46 objects carry a byte ID and UTF name. The i32 sprite count is zero.
* String and script registers each start with an i32 count. Each register
  has a UTF name and i32 byte length excluding the length field, then an
  i16 next ID and i32 count. Generic is empty. SpriteConfigs has 210
  entries, SpriteOverlayConfigs has eight and ContextMenuConfigs is empty.
  Script records have byte flags 3 (loaded and Base prefix elided), i16 ID,
  64-bit version and UTF short name. The client checks script versions.

Ruzoid sends an explicit subset of public server options including its
effective limits. The client parses counted options by name. Secrets and
local paths are excluded. `SandboxOptions.load` uses the same keyed approach
for sandbox settings. Counts and byte lengths must be computed after encoding.

**UNVERIFIED** — modded dictionaries, Steam and coop sections, other roles,
multi-window RequestData, simulation and entry into a playable world.

## Generated world verification on 2026-12-22

This historical experiment used the first dictionary importer. The current
server prepares a small dictionary directly in Rust, as described below.

All 1046 indexed profession positions in the four installed map scripts
matched both reassembled region tables in order. All 269 sandbox key/value
pairs matched both reference worlds. The stock server ran on loopback in
a separate blank directory to initialize the vanilla dictionary. It exited
before the Ruzoid run. The exported ZIP was 40657 bytes.

The stock 42.23.0 client used a private test account on IPv4 loopback with
`-nosteam`. Ruzoid advertised 24 players, changed the Muldraugh chef list
to two points and sent 4 regions and 127 parts. The block size changed
because Ruzoid publishes only 14 explicit server options.

| Local time | Observation |
| --- | --- |
| 00:29:39.337 | Client sent Login |
| 00:29:39.890 | Ruzoid registered and authenticated the account |
| 00:29:40.180 | Client reported receiving connection details |
| 00:29:40.212 | Client moved from CheckMods to Finish |
| 00:30:14.581 | Client reported lua-connected |
| 00:30:14.584 | Ruzoid received LoadPlayerProfile for slot zero |
| 00:30:24.694 | The profile lookup timed out and the session closed |

The client displayed a profile load error. No profile reply was implemented
in this stage. This verifies the generated setup through the first lookup.
**UNVERIFIED** — actual character placement, the spawn menu with these
overrides and multiple simultaneous stock clients.

## Independent server definitions

`WorldDictionary.init` requires a serialized dictionary and its end marker.
`DictionaryData.loadFromByteBuffer` reads counted lists. On a client,
`DictionaryDataClient.parseCurrentInfoSet` assigns server IDs to the
corresponding local scripts by full type name. `ScriptsDictionary` checks
versions for the scripts marked as loaded in the received registers.
`SandboxOptions.load` reads counted, named settings.

Ruzoid assigns sequential item IDs to its own supported starting wardrobe.
The same assignment drives the character inventory and connection data.
IDs must stay stable after a profile is saved. The original captured numeric
IDs have no role in this allocation. No world entities, erosion objects,
sprite scripts or overlays are registered for this initial world.
A count of zero declares each empty set. Ruzoid specifies the five
calendar and day-length options used by its clock and lets the client
retain its defaults for the remaining sandbox options. Each spawn region
has a small local default and supports administrator-supplied coordinates.

The two reference worlds used full registries. The smaller dictionary
passed initialization on the stock client during [both standalone
joins](PROFILE.md#standalone-rust-verification-on-2026-12-22). With 42
or 43 starting types the server sent three ConnectionDetails parts per
connection. Generic items, world edits, saved chunk compatibility and
entity simulation remain **UNVERIFIED**.
