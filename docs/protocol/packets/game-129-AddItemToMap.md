# AddItemToMap

[Packet index](README.md#two-player-observations) · Game ID 129 · `86 00 81` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 10 | 86–233 | 9 | RO-1 | 2339 | 10683 |
| N | Server | 4 | 91–125 | 2 | RO-1 | 39874 | 40012 |
| T | Server | 113 | 84–509 | 39 | RO-1 | 640 | 6802 |
| U | Server | 13 | 84–169 | 10 | RO-1 | 2735 | 3980 |

Reference: `PacketTypes.PacketType.AddItemToMap` and `AddItemToMapPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Create a world item on a square. A serialized world object follows the envelope. Its remote buffer describes the object to install in the loaded world. The client adds it to the relevant square.

## Inventory drop

M records one complete drop. The following envelopes share reliable ordered
channel 1. Times are relative to the request in the recording.

| Frame | Time | Sender | Message | Bytes |
| --- | ---: | --- | --- | ---: |
| M2330 | 0 ms | Client | [120](game-120-ItemTransaction.md) Request, inventory → floor | 30 |
| M2333 | 24.1 ms | Server | 120 Accept, duration field 10 | 38 |
| M2337 | 66.0 ms | Server | [126](game-126-RemoveInventoryItemFromContainer.md) remove one item from the inventory | 12 |
| M2339 | 104.1 ms | Server | 129 add the same item to its floor square | 176 |
| M2339 | 104.1 ms | Server | 120 Done, duration field 10 | 38 |

The instance ID matches across all five envelopes. Each transaction
message names the same floor square as the 129 body. The two M2339
records occur in the order shown. The recorded elapsed times are
observations and impose no scheduling requirement.

`TransactionManager` checks destination capacity and schedules the
accepted operation. `Transaction.updateItem` resolves the item in the
source inventory, handles equipment removal and invokes the floor-drop
operation. The server sends Done only after processing the transfer.
On the client, 126 removes the old instance by ID, 129 installs the
world object and Done changes the matching transaction state.
The [timed unequip](game-122-NetTimedAction.md) action is a separate
exchange. Neither a timed action nor an acknowledgment alone creates
a world item.

## World inventory object

All ten M envelopes have the following form, derived from
`IsoWorldInventoryObject.save`, `InventoryItem.saveWithSize` and
`IsoObject.writeToRemoteBuffer`. Offsets start at the game marker.
Numeric fields use big endian. Total size is 56 + N bytes.

| Offset | Type | Field |
| ---: | --- | --- |
| 3 | u8, u8 | Serialized object flag 1, world inventory class 6 |
| 5 | 3 × f32 | Placement offsets X, Y, Z in tiles |
| 17 | 2 × f32 | Zero display offsets |
| 25 | i32 | N, length of the following version-253 item record |
| 29 | i16, i8, i32 | Dictionary index, marker −1, inventory instance ID |
| 36 | N − 7 bytes | Item-specific save fields from the authoritative inventory |
| 29 + N | f64 | World age in hours at placement |
| 37 + N | u8 | Zero flags, no entity extension or extended placement |
| 38 + N | 4 × i32 | Square X, Y, Z and object index within the square |
| 54 + N | 2 × boolean | Special-object list false, world-object list true |

The client resolves the item through its dictionary and requires a loaded
square. `IsoObject.loadFromRemoteBuffer` adds the object to the square's
world-item list and uses the index in the complete object list. An index
outside the current insertion range causes an append. The index is separate
from the inventory instance ID. Ruzoid emits nonnegative indices, placement
offsets from 0 to 1 and bounded item records of 8 through 4096 bytes.

`AddItemToMapPacket.parse` enables insertion into the full object list.
Index zero inserts before any existing terrain and furniture. The world
item list independently receives an append. If a server reserves the first
slots for loose items, every recipient must see those insertions in
order. A [removal](game-132-RemoveItemFromSquare.md) shifts later indices.
For a fresh replay, rewrite the four-byte index at offset 50 + N (here N
is the item **byte length**) to the current position. This does not change
the instance ID, drop age or placement. The packet carries no revision or
duplicate suppression token.

N39874–39875 and N40010–40012 carry other classes (18 and 0).
The nine N transactions instead use an object container. These frames
cannot establish another inventory-to-floor variant.

T640 is a 156-byte class 6 insertion with a 100-byte item at index 1.
The [pickup](game-120-ItemTransaction.md#floor-to-inventory) at T678–699
targets that instance and removes the same index.
T3903 also inserts a loose world object after a [bag removal](game-126-RemoveInventoryItemFromContainer.md).
The 423-byte envelope carries a 367-byte [child record](game-125-AddInventoryItemToContainer.md#carried-bag).

For a bag that stays on the ground, changing one child replaces the cached
placement for future observers. Its tile, offsets, insertion index and age
stay fixed. Existing observers receive a container change through
[125](game-125-AddInventoryItemToContainer.md) or
[126](game-126-RemoveInventoryItemFromContainer.md). A second 129 would
insert a duplicate object. This combination is **UNVERIFIED** on stock clients.

**UNVERIFIED** — entity-bearing items, extended placement, the two other
object classes and persistent world-object reconciliation.

[Sanitized fixture tests](../../../crates/protocol/tests/floor_item.rs)
