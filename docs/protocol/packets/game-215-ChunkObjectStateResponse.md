# ChunkObjectStateResponse

[Packet index](README.md#two-player-observations) · Game ID 215 · `86 00 d7` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 194 | 20–478 | 37 | R | 490 | 11021 |
| N | Server | 121 | 20–478 | 32 | R | 4169 | 47719 |

Reference: `PacketTypes.PacketType.ChunkObjectStateResponse`. Observed sizes are samples, not protocol limits.

## Interpretation

The server can return object state for one chunk listed in
[ID 216](game-216-ChunkObjectStateRequest.md). The request counts coordinate
shorts in pairs. A loaded chunk with no serialized state produces no reply.
An unavailable chunk can be deferred. Each response addresses one chunk
independently of [saved chunk transfers](game-040-SentChunk.md).

## Build 42.23.0 reference layout

All multibyte values use big-endian order. After `86 00 d7`, two i16
values give the chunk X and Y in 8-tile units. One or more records follow
without a count. Each begins with a packed square. A standalone i16
`-1` in that position ends the message.

| Field | Meaning |
| --- | --- |
| i16 square | Local X + 8 × local Y + 64 × floor. Local X and Y are 0–7 |
| i16 index | Zero-based position in the square's object list |
| i32 hash | Java string hash of the object's `getObjectName()` |
| i16 size | Positive byte length of this object's state alone |
| size bytes | State encoded by the named object |

`ChunkObjectStateRequestPacket.parse` and `IsoChunk.saveObjectState`
emit only nonempty records. `GameClient.receiveChunkObjectState` ignores
an unloaded chunk. `IsoChunk.loadObjectState` skips the declared bytes
for an absent square, invalid index or mismatched name hash. Otherwise
it calls the object's `loadState`. No revision or request number is
present and this handler sends no acknowledgement.

## Local reference check

In the Build 42.23.0 run `reference-130053`, the ID 216 lists in frames
1329 and 1333 contained the respective chunk coordinates of the two
37-byte replies in frames 1331 and 1334. The record order varies.

| Frame | First square / index | Second square / index |
| ---: | --- | --- |
| 1331 | 16 / 2, Door, closed and unlocked | 19 / 2, Window, locked |
| 1334 | 55 / 2, Window, locked | 56 / 3, Door, closed and locked by key |

* `Door` hashes to `0x002097ce`. `IsoDoor.saveState/loadState` use seven
  bytes, three u8 flags for open, locked and locked by key, then an i32
  key ID. An open-state change also switches the displayed door sprite.
* `Window` hashes to `0x9a70c810`. `IsoWindow.saveState/loadState` use
  one u8 locked flag. This record carries no pane damage or broken glass.

The [fixture tests](../../../crates/protocol/tests/terrain_observed.rs)
replace absolute chunk coordinates with (1, 2) and both key IDs with 1.
They retain local square positions, object indices, name hashes, sizes,
state flags, record order and terminators. The
[reference codec](../../../crates/protocol/src/reference/simulation.rs)
returns each state as a bounded byte slice and does not modify the world.

### Television state

The same run through frame 3820 had 17 replies containing 27 door,
16 window and eight television records. `IsoTelevision.getObjectName`
returns `Television`, whose Java hash is `0x28469432`. The latter eight
records, in frames 3308, 3764 and 3820, each occupied 185 state bytes
and contained ten presets. These counts describe the samples only.

`IsoWaveSignal.saveState/loadState` serialize an i32 preset count,
then each preset's UTF-8 name with an i16 byte length followed by its
i32 frequency. A u8 power flag, i32 current channel and f32 device volume
end the record. Loading replaces the preset list and applies the three
device settings. An in-memory check consumed exactly the declared bytes
of each sample. No preset names or device data are kept in the fixtures.

## Ruzoid window snapshots

The same reference run includes complete window-only replies. Frame 3308
has a single unlocked window at packed square 10, index 2. Frame 6272
has a locked window at square 13, index 2 and an unlocked one at square
36, index 3. Their sizes are 20 and 31 bytes. The
[encoder tests](../../../crates/protocol/tests/terrain_observed.rs)
change only the two chunk coordinates to (1, 2).

`IsoWindow.smashWindow` does not establish a lock value. Ruzoid only
replays an explicit `window_locks(reset_id,x,y,object_index,locked)` row
from the active reset. The same ground-floor pane must have a verified
saved impact with that exact object index. An invalid, duplicate or
unmatched row fails restoration. Missing rows leave the lock unknown.
Neither smashing a pane nor a client's request can create a lock row.

On a nearby [216 request](game-216-ChunkObjectStateRequest.md) the server
can send one reliable unordered 215 per requested host chunk, with up to
64 distinct ground-floor objects in increasing packed order. It sends
no empty response. A repeated request coalesces while pending. The tick
rechecks visibility and shares its four-message window budget with
[pane](game-089-SmashWindow.md) and [glass](game-137-AddBrokenGlass.md)
replay. Sending a saved lock performs no gameplay decision or database write.

## Door snapshots

The same Build 42.23.0 run has a 43-byte door-only reply at frame 5255.
Packed squares 57 and 58 each have an index-2 door. The first is closed
and the second open. Both are unlocked with key ID −1. Frame 6579 has
a single closed key-locked door on packed square 63 at index 3.
The [encoder tests](../../../crates/protocol/tests/terrain_observed.rs)
retain both layouts with chunk coordinates replaced by (1, 2) and the
positive key ID replaced by 1. Frames 1331 and 1334 above establish
both relative orders when a window and door share a response.

The door state is the seven-byte `IsoDoor.saveState` payload.
`IsoDoor.checkKeyId` can return −1 when no key identity is available.
This transfer carries neither health nor the last actor from a
[197 door report](game-197-SyncIsoObject.md#door-report).
The receiver applies the state to an existing matching object. It
does not create a door or run a player toggle.

Ruzoid accepts only explicit local `door_states` rows for ordinary
ground-floor doors in its [static address index](../../../tools/map-discovery.md#ordinary-doors).
Each row has `reset_id`, tile `x` and `y`, `object_index`, three integer
flags `open`, `locked`, `locked_by_key` and an i32 `key_id`. Flags must
be zero or one and the key identity must be at least −1. This subset
excludes open locked doors and key-locked doors with the lock flag
clear. Other door types and flag combinations remain **UNVERIFIED** for
these addresses. Nothing is inferred from a sprite or client report.

On startup the worker merges these rows with validated window locks in
the same reset. One host square can supply at most one state. No row
means no response for that object. The tick schedules the combined
snapshot on a visible ID 216 request. A door-only chunk does not
cause an unsolicited window, glass or door update on world entry.

`IsoChunk.loadObjectState` matches the loaded square, index and class
hash. For an existing door `IsoDoor.loadState` sets the open flag and
selects the corresponding sprite when it differs, then applies both
locks and the key identity. An authorized [door transition](game-197-SyncIsoObject.md#authoritative-ordinary-doors)
refreshes only that entry in the merged response after commit. A
viewer unable to receive the immediate actor-specific update can
receive this snapshot instead. The snapshot carries no actor effects.

**UNVERIFIED** — Other object classes on the wire and Ruzoid delivery
of authoritative door and window lock snapshots to a stock client.
