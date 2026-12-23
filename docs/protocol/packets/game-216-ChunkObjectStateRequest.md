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
