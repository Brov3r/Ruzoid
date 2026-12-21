# Profile enumeration and immediate queue admission

Target [Build 42.23.0](VERSION.md), direct IPv4 with Steam disabled. These
messages follow [ConnectionDetails](LOGIN.md). Frame numbers refer to the
[two official joins](RAKNET.md). Offsets start at the `86` game marker after
RakNet reassembly. Multi-byte game fields are big-endian.

## Two observed paths

| Step | A, new character | B, returning character |
| --- | --- | --- |
| Client requests slot zero (`86 00 04 00`) | 304 | 236 |
| Server replies | 306, absent | 238–240, present |
| Client requests slot one (`86 00 04 01`) | — | 242 |
| Server reports absent slot one | — | 244 |
| Client exits MainScreenState, local time | 22:11:26.918 | 22:17:11.003 |
| LoginQueueRequest | 316 | 246 |
| ConnectionImmediate | 318 | 248 |
| Client exits LoadingQueueState | 22:11:27.240 | 22:17:11.319 |
| First outfit descriptor request | 320 | 250 |
| CreatePlayer much later, after loading data | 670 | — |

The client asks for one slot at a time. A present response increments the
index. An absent response ends enumeration even when no characters exist.
The client checks whether a living main character exists before entering
the loading queue. `LoadingQueueState` sends the queue request on entry.
The immediate reply allows the move to `GameLoadingState`. A screen for
character selection does not follow from the queue reply alone. Visible UI
must be checked separately. Do not equate opening an editor with sending
CreatePlayer or entering a world.

## LoadPlayerProfile

Both directions use ordinal 4. The client sends exactly one slot byte after
the prefix. An absent response is exactly `86 00 04 00` followed by the
requested slot. There are no trailing character fields. The following table
describes the complete 4,028-byte B238–240 response.

| Offset | Bytes | Field |
| --- | ---: | --- |
| 0 | 3 | `86 00 04` |
| 3 | 1 | Present flag 1 |
| 4 | 1 | Slot 0 |
| 5, 9, 13 | 4 each | X, Y, Z as IEEE 754 binary32 |
| 17 | 4 | World version 253 |
| 21 | 1 | Dead flag 0 |
| 22 | 2 + 6 | Signed byte length and UTF-8 name |
| 30 | 4 | Signed character data length 3,994 |
| 34 | 3,994 | Opaque serialized character |

All profile and queue records are reliable and ordered on channel zero.
B238–240 use three `70` fragments (1,432, 1,432 and 1,164 body bytes),
group 4 and order index 2. B244 uses index 3. Other replies use `60`.
A306 uses index 2. The official voice reply consumed the preceding ordered
position. Ruzoid allocates indices from the actual outbound stream.

The reference server looks up a slot by user and world in no-Steam mode.
The recorded checks covered only an empty roster or a single living main
character. The codec accepts finite coordinates and version 253 player records
from 1 through 32768 bytes, bounded to fit all supported RakNet MTUs. Validate the string length, UTF-8 and remaining body before
copying data. The saved name in B matches the corresponding Login name.
**UNVERIFIED** — other character layouts, versions, dead characters,
additional occupied slots, and gaps in a roster.

## LoginQueueRequest

The client sends exactly `86 00 02`. Both server replies are `86 00 02 01`.
The final byte denotes ConnectionImmediate. A318 uses index 3 and B248
uses index 4. The official server can wait for capacity, but neither trace
includes PlaceInQueue. **UNVERIFIED** — wait-list
payloads, capacity policy and position updates.

A320 and B250 are `86 00 2b 01 01` in reliable unordered records. They
request ZombieOutfitDescriptors, confirming progress beyond the queue.
Next come PlayerZombieDescriptors, RadioData and WorldMap requests in
both captures, followed by Checksum at A351/B285. Those later world-loading
steps are separate from profile enumeration and admission.

## Reference evidence

Read-only checks under `.decompiled/zombie/` used
`network/packets/connection/LoadPlayerProfilePacket.java` for the fields and
next-slot behavior, `savefile/ClientPlayerDB.java` and `Lua/LuaManager.java`
for the loaded and alive checks, `network/GameClient.java`,
`network/LoginQueue.java`, `network/packets/connection/QueuePacket.java`
and `gameStates/LoadingQueueState.java` for admission, and
`network/packets/RequestDataPacket.java` for the first loading request.
The private client connection and debug logs establish the screen-state
timing above. Raw profiles, names, credentials and coordinates stay private.

## Live verification on 2026-12-21

The stock Build 42.23.0 client used the isolated no-Steam profile on IPv4
loopback. Local times are from the respective Ruzoid and client logs.

| Milestone | Empty roster | Returning sample B |
| --- | --- | --- |
| Ruzoid sent the living slot-zero profile | — | 23:07:18.952 |
| First empty slot | 0 at 23:09:29.789 | 1 at 23:07:18.962 |
| Client exited MainScreenState | 23:10:11.775 | 23:07:19.028 |
| Client requested queue admission | 23:10:12.062 | 23:07:19.287 |
| Ruzoid sent ConnectionImmediate | 23:10:12.063 | 23:07:19.289 |
| Client exited LoadingQueueState | 23:10:12.067 | 23:07:19.304 |
| Ruzoid received ZombieOutfitDescriptors request | 23:10:12.590 | 23:07:19.962 |
| Client logged connection loss after process exit | 23:10:22.596 | 23:07:29.968 |

With an empty roster, the client displayed the four spawn regions, followed
by the profession and traits screen and then the appearance editor. Selecting
Muldraugh and continuing with defaults reached Play. The client sent the queue
request only after Play. The returning run proceeded directly to loading.

Both historical checks ended successfully at the first loading resource request. They
did not send that resource or reach the later CreatePlayer exchange.
The later persistence experiment below extended these checks.

## Persistent admission

The no-Steam lookup key is the authenticated SQLite player ID, the world
reset ID and slot zero. A missing row terminates the scan immediately.
A present row carries the stored spawn and serialized record with the
account username. A slot one query then ends the scan. This server supports
one living primary player per account. The queue opens after the terminal
response. Admission is immediate because the account already holds a slot.

The [loading exchange](LOADING.md) follows. In A the client sends the
[editor submission](CREATE.md) only after loading the initial terrain.
The server selects a tile from the region and profession or the unemployed
fallback, centers X and Y, and commits the [initial player](CHARACTER.md)
before returning it. Creation uses an insert with a unique key. A second
submission cannot overwrite a living player. A disconnect after commit is
recoverable through the next slot-zero lookup. B loads the profile directly.

`MapSpawnSelect.fillList` takes the title and description from the installed
map returned by `getMapInfo(region.name)`. An unknown region gets an empty
description. Sending a description in the region table has no stock UI
effect. `ConnectedPacket` reads `ServerWelcomeMessage` for the local player
when entering chat. This happens after profile enumeration and queue exit.

## Live persistence experiment on 2026-12-22

Two isolated stock 42.23.0 no-Steam sessions used the same SQLite database,
with both processes restarted in between. This experiment used the earlier
runtime that read client metadata. It establishes profile behavior independently
of the reduced registry used by the standalone server.

| Server event, local time | Empty roster | After restart |
| --- | --- | --- |
| Primary lookup | 00:51:06.429, absent | 00:54:01.829, present |
| Queue admission | 00:51:21.886 | 00:54:02.201 |
| Map resource sent | 00:51:24.514 | 00:54:03.225 |
| Initial chunks requested | 00:51:38.063 | 00:54:09.109 |
| Primary slot committed | 00:51:40.858 | No new insert |
| LoginQueueDone received | 00:51:43.042 | 00:54:26.578 |

The user interface offered region, profession and appearance selection on
the first run. The server selected the configured Muldraugh tile center.
The initial version-253 player had 3540 bytes. A read-only query after the
second run found one row with the same creation timestamp, position and size.
The returning client sent `player-connect` at 00:54:28.237 and received a
disconnect. This is the current boundary. A playable world and automatic
saving of later gameplay changes remain **UNVERIFIED**.

## Standalone Rust verification on 2026-12-22

The unmodified client joined a fresh Ruzoid database on IPv4 loopback with
Steam disabled. The operator selected the character in the stock client.
The server used its own Rust definitions, the configured Muldraugh spawn
and an empty recorded media list. An earlier five-item experiment reached
CreatePlayer but failed definition validation. SQLite contained no partial
character. The successful creation run used 42 starting item types.
Ruzoid restarted with the same database and one additional type appended
to the generated list before the returning run.

| Event, local time | Creation | After restart |
| --- | --- | --- |
| Authentication complete | 01:10:22.628 | 01:15:14.704 |
| Slot zero lookup | 01:10:36.269, absent | 01:15:28.916, present |
| Immediate admission | 01:10:54.447 | 01:15:29.302 |
| First terrain request | 01:11:04.028 | 01:15:33.863 |
| SQLite insert committed | 01:11:07.339 | No insert |
| Server received LoginQueueDone | 01:11:10.443 | 01:15:35.846 |
| Client sent PlayerConnect | 01:11:44.561 | 01:15:37.005 |
| Client received disconnect | 01:11:44.575 | 01:15:37.039 |

Read-only queries before and after the restart returned a single primary
record with the same creation timestamp, version 253, 3560 bytes and the
configured tile center. The client logged receipt of the created player.
On the second run it continued directly from profile lookup into the queue.
The automated lifecycle test also compares the restored player bytes with
the complete player returned by the creation response.

The client waited for a PlayerConnect response on both runs. Ruzoid closes
the connection at the first game request after loading. Neither run
demonstrates ongoing gameplay or the display of the chat greeting.
