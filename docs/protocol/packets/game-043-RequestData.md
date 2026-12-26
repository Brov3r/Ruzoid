# RequestData

[Packet index](README.md) · Game ID 43 · `86 00 2b` · **Both directions**

Transfer world settings and named loading resources, including multipart data.

The server pushes resource 0 after [SpawnRegion](game-117-SpawnRegion.md). The client requests
resources 1–4 after [LoginQueueRequest](game-002-LoginQueueRequest.md) and resource 5 later. All share this ID.
Read the operation byte and then the resource byte before choosing a layout.

## Framing

Each request is exactly `86 00 2b 01 id`. `RequestDataPacket.doSendRequest`
uses `86 00 2b 02 id` and raw contents for payloads smaller than 1024 bytes.
Larger payloads use `86 00 2b 03 id` with three big-endian i32 values
(total payload bytes, byte offset, byte count) and the indicated slice.
Offsets start at zero and advance in 1024-byte steps. Outfits use four
parts ending in 938 bytes. In both captures radio data uses fourteen parts ending in 68
bytes. A345 and B279 each contain the final two radio records. The
`RequestDataManager` 204800-byte acknowledgement window is never reached.

The Java PartDataACK ordinal is 4. The five-byte client message in the
next section uses ordinal 3 and cannot be identified as that ACK.

## ConnectionDetails

A73–204 and B76–206 each contain 131 reliable unordered RequestData
messages. `86 00 2b 03 00` precedes i32 total byte count, i32 offset,
i32 part length and the part. Offsets advance by 1024, the last part has
273 bytes at offset 133120. Both runs cover 133393 bytes without gaps
or overlaps. Each part is a complete `40` record, distinct from a RakNet
fragment. Two records can share the last datagram. `RequestDataManager.sendData` pauses at 204800 bytes. Ruzoid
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

**UNVERIFIED** — modded dictionaries, Steam and coop sections, other roles
and multi-window RequestData. See [ConnectedPlayer](game-007-ConnectedPlayer.md) for the
separate local player reply after world loading.

## Sprite versions required by the client

The earlier [world dictionary](#vanilla-dictionary-version-1) carries signed 64-bit versions
for SpriteConfigs and SpriteOverlayConfigs. During initialization,
`ScriptsDictionary.parseLoadListClient` resolves each loaded entry by
name and verifies the version against the client's script. The registry
order assigns IDs within a world. Preserve that order for the lifetime
of a world. The following field layout describes the reference game.

The vanilla input is the entity declarations beneath
`media/scripts/generated/entities`. The 219 entity declarations have 210
sprite components and eight overlay components. `ComponentScript.getName`,
`SpriteConfigScript.getVersion` and `SpriteOverlayConfigScript.getVersion`
describe a UTF-8 stream of adjacent textual fields without delimiters.
It starts with the short entity name and validity as a lowercase boolean.
The valid layouts in this build use the following nested values.

* Face order follows `SpriteConfigManager` slot order N (or SINGLE), W,
  S, E, N_OPEN, W_OPEN. Absent slots contribute nothing. A face contributes
  the original face label and decimal layer count. Each layer contributes
  its row count followed by rows, each prefixed by its tile count.
* A named tile contributes its name and flags `falsetrue`. A placeholder
  contributes `true` and the lower-case blocking flag in the source.
* Overlay styles group faces under a combined style and progress key
  (`style_progress`). The key is followed by the separate style progress
  field, which remains zero. The styles use Java string map bucket order,
  keeping declaration order inside each bucket.

`VersionHash` computes SHA-256 over this stream. Interpret the first eight
digest bytes as a signed little-endian integer. The packet writes that
integer in big-endian order.

## Initial resources

After [immediate queue admission](game-002-LoginQueueRequest.md), the stock no-Steam client
calls `GameClient.GameLoadingRequestData` and asks for four resources.
The following 24 complete game messages match byte for byte between the
two [reference joins](README.md), including the outfit seeds. Transport
sequence numbers and framing are excluded from this comparison.

| ID | Resource | Request A / B | Response A / B | Payload bytes |
| --- | --- | --- | --- | ---: |
| 1 | ZombieOutfitDescriptors | 320 / 250 | 322–325 / 252, 253, 255, 256 | 4010 |
| 2 | PlayerZombieDescriptors | 327 / 261 | 329 / 263 | 2 |
| 3 | RadioData | 331 / 265 | 333–345 / 267–279 | 13380 |
| 4 | WorldMap | 347 / 281 | 349 / 283 | 5 |

Every record in this exchange has RakNet flag `40` (reliable unordered).
The client issues each request once the preceding resource is complete.
`RequestDataPacket.sendNextRequest` sets the loading flag to complete after
the map response. The next observed step is Checksum at A351 / B285.
A map symbol download does not transfer terrain chunks.

## Payloads

* `PersistentOutfits.save` and `load` agree on four ASCII bytes `PSTZ`,
  i32 version 1, i16 variant count 500 and 500 big-endian i64 seeds.
  `PersistentOutfits.init` originally chooses nonnegative values below
  2147483647 on the server. Ruzoid derives them deterministically from the
  world identity so all peers and later sessions see the same variants.
  Its generator is a local choice independent of the game's random sequence.
* `RequestDataPacket.receivePlayerZombieDescriptors` reads a signed i16
  count. Both replies indicate zero reanimated player descriptors.
* `RecordedMedia.sendRequestData` and `receiveRequestData` exchange an i32
  count followed by that many UTF strings with signed i16 byte lengths.
  The two vanilla worlds have 352 distinct 36-byte lowercase UUIDs in
  ascending order. The keys of `RecMedia` in the installed
  `media/lua/shared/RecordedMedia/recorded_media.lua`, sorted as in the
  initialization script, reproduce all 13380 bytes of both responses.
  The standalone server starts without registered recordings. Its
  FullData response is `86 00 2b 02 03 00 00 00 00`, carrying i32 zero.
  `RecordedMedia.receiveRequestData` clears the pending entries before
  reading the count. `load` adopts the received IDs, then `register` can
  append definitions from the client's own scripts. The codec also
  supports the full 352 records for comparison with the reference.
* `WorldMapServer.sendRequestData` and `WorldMapClient.receiveRequestData`
  use `SymbolSaveData`, starting with a u8 font count. When this is zero
  there are no font names. An i32 shared symbol count follows. Both values
  are zero for the new world.

## Exploration overlay

After [radio](game-294-RadioServerData.md) and [fishing](game-218-FishingData.md),
the client requests its exploration overlay. Both directions use reliable
unordered records.

| Exchange | A | B | Request bytes |
| --- | --- | --- | --- |
| PlayerVisited | 389 → 391–394 | 304 → 306–309 | `86 00 2b 01 05` |

PlayerVisited uses RequestData resource 5 separately from the four
initial requests. The body contains two i32 lengths and zlib-compressed
visited tiles. The original size is 4016016 bytes in both captures,
compressed to 3913 and 3925 bytes respectively. For an absent user map
`WorldMapVisitedServer.sendRequestData` writes two zero lengths and
`WorldMapVisited.receiveRequestData` returns immediately. Ruzoid uses
this explicit absence case in a FullData reply until exploration is saved.

## Test evidence and limits

The request fixtures are the five-byte envelopes from A320, A327, A331
and A347. Full responses A329 and A349 contain only empty counts.
The partial fixtures retain the A322 header through the variant count,
the A333 header through the first string length, and the final A325 and
A345 framing words. They exclude outfit seeds, media IDs and transport metadata.

The exploration request fixture comes from A389.

On 2026-12-22 the stock client accepted the standalone server's empty
recorded media reply at 01:07:14, requested the shared map, completed
dictionary initialization and reached CreatePlayer. This also exercised
loading with only the emergency station and no saved exploration.

**UNVERIFIED** — nonempty reanimated player lists and shared map layers,
modded or reordered recorded media lists, restoration
of visited tiles, and multi-window transfers.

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

The client displayed a profile load error. That build ended at the first
lookup. The [later standalone runs](game-004-LoadPlayerProfile.md#standalone-rust-verification-on-2026-12-22)
confirmed selection and restoration of a configured tile center.
**UNVERIFIED** — the spawn menu with these specific overrides and multiple
simultaneous graphical clients.

## Capacity and identities

Both reference sessions used the first connection slot. The
`ConnectionDetails` capacity field is an i32, but the slot at offset 6
is a single byte. The reference server derives it from the primary
player ID divided by four. `ConnectToServerState` reads this byte and
`GameLoadingState` uses -1 as a waiting sentinel on one loading path.
The client also checks the range 0–1023 for a network player ID in
`network.fields.character.Player`. These IDs are distinct from SQLite
account keys and the earlier [transport index](README.md#multi-peer-transport-and-voice).

Ruzoid currently admits at most 128 game slots per world. A larger pending
transport reserve leaves that limit intact. Never truncate a transport
index into the game slot or recycle an occupied slot for another player.
**UNVERIFIED** — support for larger worlds, including simultaneous
observation of many players, ID reuse and split-screen characters.

## Independent server definitions

`WorldDictionary.init` requires a serialized dictionary and its end marker.
`DictionaryData.loadFromByteBuffer` reads counted lists. On a client,
`DictionaryDataClient.parseCurrentInfoSet` assigns server IDs to the
corresponding local scripts by full type name. `ScriptsDictionary` checks
versions for the scripts marked as loaded in the received registers.
`SandboxOptions.load` reads counted, named settings.

Ruzoid sends the [embedded catalog](../../CATALOG.md) in resource 0.
The owner's startup thread reads Base items in ascending local ID order
(0–5092), followed by Base entities (5093–5311). It strips the exact
`Base.` prefix because the module is already identified by index 0.
The first 55 names retain their previous saved IDs. The 46 erosion names,
210 sprite scripts and eight overlay scripts use three independent ID
spaces, each in binary short-name order. Their [versions](#sprite-versions-required-by-the-client)
come from the corresponding client declarations. Texture-only names and
ordinary tiles do not populate the empty dictionary sprite register.
No reference-server file, packet payload or captured assignment supplies
the catalog. The [sanitized header](../../../crates/protocol/tests/fixtures/world-dictionary.bin)
checks the counts, module and first list framing independently.

The server binds the exact dictionary including its end marker to the
world's reset ID and build. A change to names, ordering, flags or script
versions requires an explicit migration. A conflicting binding prevents
startup before admission. Slot selection and public options are outside
the binding. The same bytes back every part and retry for every client.
Registration alone does not grant inventory or entity operations.

Ruzoid specifies the five
calendar and day-length options used by its clock and lets the client
retain its defaults for the remaining sandbox options. Each spawn region
has a small local default and supports administrator-supplied coordinates.

The two reference worlds used full registries. The smaller dictionary
passed initialization on the stock client during [both standalone
joins](game-004-LoadPlayerProfile.md#standalone-rust-verification-on-2026-12-22). With 42
or 43 starting types the server sent three ConnectionDetails parts per
connection. See the [subsequent stock run](../SOLO.md) for admission
using the expanded registers. General saved chunk compatibility and
entity simulation remain **UNVERIFIED**.

### Local verification on 2026-12-26

The Windows release produced a 121,565-byte dictionary and 120 resource-0
messages with default settings. Ruzoid sends fewer public options than the
reference. The [startup test](../../../crates/server/tests/unit/bootstrap.rs)
checks the captured prefix, repeatability and conflict refusal.
The [transport test](../../../crates/server/tests/unit/udp/auth.rs)
uses a synthetic session with a nonzero slot, delays ACKs until the sender
stalls, then checks the offsets and every emitted part through the tail.
An independent local read of the saved dictionary verified all names, IDs,
module and flag bytes, register lengths, signed versions and the end marker
against the embedded SQLite records. This verifies Ruzoid's serialization.
The stock 42.23.0 client completed `WorldDictionary.init` in a new
session and on a subsequent connection to the same restored world.
The server acknowledged entry with both `returning=false` and
`returning=true`. The client saw the saved kitchen location and the
same unequipped polo and could [craft with it](game-122-NetTimedAction.md#ripping-clean-cotton).
This exercises the full transfer and selected item resolutions.
Individual behavior of every script and component remains **UNVERIFIED**.

[Fixture tests](../../../crates/protocol/tests/loading.rs) · [Reference joins](README.md#evidence-and-units) · [World fields](../../../crates/protocol/tests/world.rs) · [Initial transfer](../../../crates/protocol/tests/login.rs)

## Map visibility

Ruzoid keeps the initial map font and symbol counts at zero. After admission
it sends [public texture records](game-119-WorldMap.md#public-texture-records)
from the active reset on the ordered update stream. This keeps edits and
late introductions in the same delivery order. The client sets its map
data flag in `WorldMapClient.receiveRequestData` even for zero counts.

When enabled, the public connection options include `MapRemotePlayerVisibility`
with the UTF value `2` for [faction markers](game-118-WorldMapPlayerPosition.md#faction-markers).
Omitting the key leaves `ServerOptions` at its default 1. Both the server
and `UIWorldMap` evaluate this policy. Live option propagation is **UNVERIFIED**.

## Cooperative slots

Ruzoid admits one primary character per connection. The public `AllowCoop`
option is `false`. `ConnectCoopPacket.parse` still treats primary recovery
separately. See [ConnectCoop](game-008-ConnectCoop.md).
