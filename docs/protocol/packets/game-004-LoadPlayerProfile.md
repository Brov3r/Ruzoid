# LoadPlayerProfile

[Packet index](README.md) · Game ID 4 · `86 00 04` · **Both directions**

Look up a saved survivor by slot and stop scanning at the first empty slot.

Target [Build 42.23.0](../VERSION.md), direct IPv4 with Steam disabled. These
messages follow [ConnectionDetails](game-043-RequestData.md). Frame numbers refer to the
[two official joins](README.md). Offsets start at the `86` game marker after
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
| CreatePlayer after loading data | 670 | — |
| LoginQueueDone and confirmation | 680, 682 | 575, 576 |
| PlayerConnect | 689 | 580 |
| ConnectedPlayer for the local survivor | 697 | 586 |

The client asks for one slot at a time. A present response increments the
index. An absent response ends enumeration even when no characters exist.
The client checks whether a living main character exists before entering
the loading queue. `LoadingQueueState` sends the queue request on entry.
The immediate reply allows the move to `GameLoadingState`. A screen for
character selection does not follow from the queue reply alone. Visible UI
must be checked separately. Do not equate opening an editor with sending
CreatePlayer or entering a world.

## Request and reply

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

The next step is [LoginQueueRequest](game-002-LoginQueueRequest.md). A saved profile carries the
[serialized player](game-005-CreatePlayer.md#server-reply) after its own header.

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

## Persistent admission

The no-Steam lookup key is the authenticated SQLite player ID, the world
reset ID and slot zero. A missing row terminates the scan immediately.
A present row carries the stored spawn and serialized record with the
account username. A slot one query then ends the scan. This server supports
one living primary player per account. The queue opens after the terminal
response. Admission is immediate because the account already holds a slot.

The [loading exchange](game-043-RequestData.md) follows. In A the client sends the
[editor submission](game-005-CreatePlayer.md) only after loading the initial terrain.
The server selects a tile from the region and profession or the unemployed
fallback, centers X and Y, and commits the [initial player](game-005-CreatePlayer.md#server-reply)
before returning it. Creation uses an insert with a unique key. A second
submission cannot overwrite a living player. A disconnect after commit is
recoverable through the next slot-zero lookup. B loads the profile directly.
Before sending a present profile, Ruzoid checks the stored
[profession and traits](game-005-CreatePlayer.md#editor-eligibility-and-starting-experience)
against the same catalog as creation. It verifies descriptor boosts, initial
experience, recipes and nutrition along with inventory. A mismatch ends
the join without replacing the stored player. Restoring a non-default
profession on the stock client is **UNVERIFIED**.
Both paths converge at [loading completion](game-003-LoginQueueDone.md), followed by
[PlayerConnect](game-006-PlayerConnect.md) and the [local reply](game-007-ConnectedPlayer.md).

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
disconnect. That build ended the session at the first gameplay request.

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

Both runs predate the [PlayerConnect handler](game-006-PlayerConnect.md). The
client waited for a reply and received a disconnect. The later handler
submits the stored position and requested grid width to the world loop.
After admission it sends the [welcome prerequisites](game-269-InitPlayerChat.md) and
[ConnectedPlayer](game-007-ConnectedPlayer.md). The earlier runs establish character
persistence through loading. **UNVERIFIED** in these runs are gameplay,
the visible welcome message and automatic saving of later changes.

### Restoring treatment

Slot zero retains a [window injury](game-167-PlayerDamage.md#uncovering-a-window-injury)
after a clean rag is removed. The dressing fields disappear, but the
consumed first aid XP gate remains in the part. The primary profile
therefore retains earned [Doctor XP](game-172-PlayerXp.md#first-aid-experience)
and the server-created replacement rag on reconnect. After the local
introduction receipt the owner's full body snapshot carries the newly
calculated carry limit, including any renewed bleeding penalty.

[Fixture tests](../../../crates/protocol/tests/profile.rs) · [Reference joins](README.md#evidence-and-units)
