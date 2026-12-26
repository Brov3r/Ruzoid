# RemoveItemFromSquare

[Packet index](README.md#two-player-observations) · Game ID 132 · `86 00 84` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 4 | 14 | 1 | RO-1 | 39094 | 39511 |
| T | Server | 6 | 14 | 1 | RO-1 | 699 | 6206 |

Reference: `PacketTypes.PacketType.RemoveItemFromSquare` and `RemoveItemFromSquarePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Remove a specific object from a square. Two i32 coordinates X and Y, one signed floor byte and an i16 object index identify the target. The client removes the indexed object from the loaded square.

N39094, N39101, N39509 and N39511 all have nonnegative indices.
The coordinate tuple precedes the index, unlike
[SmashWindow](game-089-SmashWindow.md). Keep channel 1 ordering for
mutations of object lists.

`RemoveItemFromSquarePacket.processClient` asks the client to delay the
packet for a missing square. On a loaded square it checks only the index
against the complete object list. A valid index can remove a different
object if the client missed an earlier insertion. For loose items,
`IsoWorldInventoryObject.removeFromSquare` also removes the entry from
the separate world-item list. The client clears the item's world reference
and raises a container update. A sender must know the observer's ordered
history of [insertions](game-129-AddItemToMap.md) before targeting a slot.

In the [pickup](game-120-ItemTransaction.md#floor-to-inventory) at
T699 the game server calls `GameServer.RemoveItemFromMap` before sending
the new inventory record. The 14-byte notification names the same square
and index 1 as T640. Nearby clients need the same removal. The new
inventory record is private to the actor.

**UNVERIFIED** — out-of-date object indices and unloaded squares.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)

## Stationary furniture

The same server notification can remove a stationary object before a separate
[placement](game-129-AddItemToMap.md#single-tile-furniture-with-one-empty-container).
Its 14 bytes contain the envelope, X at offset 3, Y at 7, Z at 11 and the
signed short index at 12. This index selects the object before removal. It
does not identify a container slot. There is no sprite, instance ID, expected
class, revision, destination or success acknowledgment. The existing
`Response::RemoveItem` encoder covers this layout. Ruzoid does not currently
send it for moving furniture.

`RemoveItemFromSquarePacket.processClient` returns immediately without a
current cell. Otherwise the delay and bounds behavior above applies.
`IsoGridSquare.RemoveTileObject` removes ordinary furniture from the world
and square, updates subsequent object references and recalculates properties,
visibility, collision and pathfinding. Removing a table surface can change
the rendering offsets of later objects. The packet handler raises
`OnContainerUpdate` for an object with a primary container. Multi-tile doors
have separate removal behavior. The N removals do not establish which class
was at a given index.

For safe movement, a sender needs the source and destination object lists
as seen by each observer, including all earlier loose-item insertions and
removals. A stale but in-range index can remove unrelated furniture or terrain.
An address from the base map alone is insufficient. A repeated 132 can remove
the next object and a repeated 129 can insert a duplicate.

### Rejoining and reloading

`IsoChunk.Save(boolean)` bypasses normal chunk saving on the multiplayer
client. `IsoChunk.LoadOrCreate` can load a server buffer, cached chunk or local
base terrain. [42](game-042-NotRequiredInZip.md) with `SameOnServer` preserves
an existing cache. A server needs a durable world change and a known starting
state for each recipient before reconstructing removals and insertions.
[40](game-040-SentChunk.md) can supply an authoritative chunk. An incremental
replay would also need to track which edits were already incorporated.

`IsoChunk.doLoadGridsquare` queues coordinates after preparing squares.
`GameClient` batches them into [216](game-216-ChunkObjectStateRequest.md).
This can inform scheduling, but conveys no object-list revision, cache content
or acknowledgment of previous edits. `IsoObject.saveState` is empty for the
base class, so [215](game-215-ChunkObjectStateResponse.md) cannot reconstruct
these placements by itself.

**UNVERIFIED** — paired furniture movement, client-side handling of the new
class-0 placement subset, and reconciliation after reconnect or chunk reload.

## Removing construction

`IsoBarricade.removePlank` removes the object on the last plank.
`ISBuildIsoEntity` removes an earlier stage on the same square before
inserting its successor. A server uses the ordinary 14-byte form above
with the current pre-removal index on reliable ordered channel 1.
All higher indices shift down by one. The next
[placement](game-129-AddItemToMap.md#wooden-construction) needs the
resulting order. This message never credits building materials.
**UNVERIFIED** on live traffic for these object classes.
