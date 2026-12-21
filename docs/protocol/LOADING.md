# Loading resources on Build 42.23.0

After [immediate queue admission](PROFILE.md), the stock no-Steam client
calls `GameClient.GameLoadingRequestData` and asks for four resources.
The following 24 complete game messages match byte for byte between the
two [reference joins](RAKNET.md), including the outfit seeds. Transport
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

## Sprite versions required by the client

The earlier [world dictionary](WORLD.md) carries signed 64-bit versions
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

## Framing

Each request is exactly `86 00 2b 01 id`. `RequestDataPacket.doSendRequest`
uses `86 00 2b 02 id` and raw contents for payloads smaller than 1024 bytes.
Larger payloads use `86 00 2b 03 id` with three big-endian i32 values
(total payload bytes, byte offset, byte count) and the indicated slice.
Offsets start at zero and advance in 1024-byte steps. Outfits use four
parts ending in 938 bytes. In both captures radio data uses fourteen parts ending in 68
bytes. A345 and B279 each contain the final two radio records. The
`RequestDataManager` 204800-byte acknowledgement window is never reached.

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

## Resources after Checksum

The following independent requests come later in the same no-Steam joins.
All requests and responses here also use reliable unordered records.

| Exchange | A | B | Request bytes |
| --- | --- | --- | --- |
| RadioServerData | 365 → 367 | 291 → 293 | `86 01 26` |
| FishingData | 369 → 371 | 295 → 297 | `86 00 da` |
| PlayerVisited | 389 → 391–394 | 304 → 306–309 | `86 00 2b 01 05` |

`GameClient` and `GameServer` exchange RadioServerData and FishingData
under their respective request IDs. Neither client request has fields.

* `ZomboidRadio.WriteRadioServerDataPacket` sends i32 category count,
  then UTF category and i32 station count for each. Each station is an
  i32 frequency and UTF name. A final boolean byte reports post-radio
  silence. Both 439-byte responses include five categories. The
  Emergency category at [346,403) has one station, the Automated
  Emergency Broadcast System at 96400 in A and 103200 in B. Its frequency
  agrees with [ConnectionDetails](WORLD.md). Ruzoid advertises only this
  station and sends false for radio silence. The client iterates the counts.
* `FishSchoolManager.setFishingData` and `receiveFishingData` exchange
  i32 fish seed, i32 trash seed, i32 disabled point count and i32 chum
  point count. Both 19-byte responses have empty point lists. The game
  chooses each seed below 100000. Ruzoid derives both deterministically
  from the world's reset ID. Active fishing simulation is outside this stage.
* PlayerVisited uses RequestData resource 5 separately from the four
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
Additional fixtures retain A365, A369, A389, the single public Emergency
category from A367 and the A371 fishing packet with non-identifying seeds.

On 2026-12-22 the stock client accepted the standalone server's empty
recorded media reply at 01:07:14, requested the shared map, completed
dictionary initialization and reached CreatePlayer. This also exercised
loading with only the emergency station and no saved exploration.

**UNVERIFIED** — nonempty reanimated player lists and shared map layers,
modded or reordered recorded media lists, active fishing points, restoration
of visited tiles, additional stations and multi-window transfers.
