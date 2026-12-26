# ChunkObjectStateRequest

[Packet index](README.md#two-player-observations) · Game ID 216 · `86 00 d8` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| L | Client | 19 | 11–683 | 10 | R | 197 | 2215 |
| M | Client | 84 | 11–683 | 21 | R | 445 | 11032 |
| N | Client | 41 | 11–683 | 17 | R | 4128 | 47711 |
| R | Client | 1 | 683 | 1 | R | 625 | 625 |
| T | Client | 75 | 11–683 | 15 | R | 401 | 7214 |
| U | Client | 92 | 11–79 | 12 | R | 552 | 4304 |

Reference: `PacketTypes.PacketType.ChunkObjectStateRequest` and `ChunkObjectStateRequestPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Request chunk object states. N4128 begins with an i32 count of shorts, followed by that many shorts in X and Y pairs. The largest observed batch has 169 pairs. The response is ID 215 for chunks with available state.

The 145 client messages in M, N, L and R have between one and 169 pairs.
N4128 carries 169 and N6188 carries one. The total size is seven bytes
plus four per pair. Ruzoid checks that the count is even, within 2–450
and agrees with the remaining bytes before allocating. Each chunk
coordinate lies in `[0, 8192)` for the supported world bounds.
The V session entered with width 15 and the server rejected the 907-byte
initial request before capture started. Its size matches 225 pairs.
V936 confirms a smaller moving window with 18 pairs. W189 contains
the initial 225 distinct pairs with Y changing first. The client sends its accumulated short
list in `GameClient` and `ChunkObjectStateRequestPacket`. For batches
larger than the previous 13 by 13 limit Ruzoid requires distinct pairs
inside one 15 by 15 window. The server independently checks visibility.
`ChunkObjectStateRequestPacket` on the reference server cancels an empty
reply when a loaded chunk has no object changes.

The reference separately queues coordinates when the chunk has not
loaded yet. Processing a request without a reply is consistent with
an unchanged loaded chunk. It cannot deliver previously saved changes
without an object-state store and a deferred read path.

Ruzoid also uses validated nearby chunk requests to schedule persisted
[floor insertions](game-129-AddItemToMap.md) once per session. This is
a local loading policy. It does not implement a general chunk state reply.
T401 contains 169 pairs. The request names no individual instance,
insertion index, client inventory or object-list revision. It cannot
acknowledge a [floor insertion](game-129-AddItemToMap.md) or by itself
prove that a previous insertion has been discarded.

On 2026-12-23 a stock client rejoined a restarted Ruzoid at the original
tile. Two persisted floor instances were present in SQLite, but the
Ground panel was empty. A request may precede world publication.
Ruzoid therefore also checks up to 13 by 13 nearby chunks when publishing
the session and checks newly visible strips on accepted chunk crossings.
These checks and ID 216 use the same per-session placement set and paced
queue. Neither path treats a repeated request as evidence of unloading.

When a previously announced bag returns to range, a nearby request can
also drain deferred child changes. A new session instead receives the latest
placement once. A request outside the permitted window never subscribes
the requester to a container or reveals its contents.

**UNVERIFIED** — Larger grids, modified object state and unloading then
revisiting the same dropped instance.

## Base table lamps

The same bounded schedule also replays four explicitly registered
[independent lamps](game-214-SyncCustomLightSettings.md#independent-table-lamps)
in their own chunks. Repeated nearby queries coalesce before delivery.
A request never changes a lamp or grants control. The link between ID
216 and ID 214 is a local policy and remains **UNVERIFIED** on stock peers.

## Persisted window changes

Ruzoid can also schedule [destroyed panes](game-089-SmashWindow.md#ruzoid-policy)
and [glass](game-137-AddBrokenGlass.md#placement) on a bounded nearby request.
Each event belongs to the chunk containing its own square. Replaying a
pane with a blocked landing adds no glass. A shared landing has only
one glass entry, including after a restart. Repeated requests
coalesce during delivery and may replay completed changes because the
client's two handlers guard against duplicate objects. A replay has no
new gameplay decision or database write. A separate trusted lock record
for that exact saved pane or a saved
[ordinary door](game-215-ChunkObjectStateResponse.md#door-snapshots)
can add a [215 snapshot](game-215-ChunkObjectStateResponse.md#ruzoid-window-snapshots)
to a requested chunk. These messages leave the terrain checksum unchanged.
After an [ordinary door transition](game-197-SyncIsoObject.md#authoritative-ordinary-doors),
the next request reads the last committed opening and all other saved
states in the same chunk. Sending the initial snapshot lets this
generation propose a transition, subject to all door checks.
Ruzoid can also replay explicit [intact pane and curtain states](game-197-SyncIsoObject.md#intact-window-and-attached-curtain)
as separate ID 197 envelopes on a nearby request. This is local
replay policy. A stock ID 216 to ID 197 dependency is **UNVERIFIED**.
Replay timing on a stock
client after unloading a chunk remains **UNVERIFIED**.

## Multilevel windows

The existing X/Y request addresses the full chunk. Saved openings
can span more than 64 ground tiles because every story has its own
tile addresses. Ruzoid queues [ID 197](game-197-SyncIsoObject.md#multilevel-windows)
for the current intact pane and its verified curtain, and replays
committed [impacts](game-089-SmashWindow.md#multilevel-windows).
The client does not supply or select a floor in 216.

`IsoChunk.saveObjectState` starts its 215 loop at floor zero.
`loadObjectState` treats −1 as the terminator and divides packed
positions using Java's signed integer arithmetic. The window path
does not encode basement locks as 215. Live multilevel requests
after a restart remain **UNVERIFIED**.

## Linked double doors

A changed [double door](game-197-SyncIsoObject.md#additional-single-leaves-and-double-doors)
is replayed through its first fixed end. A request or approach covering
another chunk in its footprint schedules the same slot. Ruzoid coalesces
these requests and verifies that the entire swept rectangle is within
the viewer's chunk window before sending. Whether the client has finished
constructing every visible square is **UNVERIFIED**.

## Garage groups

A visible chunk request schedules the current committed [garage state](game-197-SyncIsoObject.md#indexed-garage-groups)
once for each group touching the chunk. The root is a member of that
chunk. All parts retain their own signed floor and object index.
The replay carries no player identity. A request never toggles a door.
Live replay when a neighboring chunk loads later remains **UNVERIFIED**.
