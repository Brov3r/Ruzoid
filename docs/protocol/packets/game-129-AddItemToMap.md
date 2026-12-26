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

## Single-tile furniture with one empty container

**UNVERIFIED** on the wire. N identifies class 0 (`IsoObject`) and class 18
(`IsoThumpable`). Neither observation establishes the specific class-0 variant
below. The [synthetic tests](../../../crates/protocol/tests/furniture.rs) exercise
only the source-derived layout. The server does not send this variant.

The server can announce a new ordinary square object to observers on reliable
ordered channel 1. This is a placement notification. It does not authorize
picking up furniture, create an inventory instance or complete a timed action.
The [sprite-name packet](game-130-AddObjectToMap.md) has different handling.

`AddItemToMapPacket`, `WorldItemTypes.createFromBuffer` and the class factory
in `IsoObject` select the object's save format. For a plain object with no
attachments, names, color, overlay, entity data or other extensions, the
following layout follows from `IsoObject.save/load`, `ItemContainer.save/load`,
`GameWindow.StringUTF`, `CompressIdenticalItems` and the remote buffer methods.
Numbers are big-endian. Offsets include the game envelope. The version is
implicitly 253. Total length is 41 + N bytes.

| Offset | Type | Field |
| ---: | --- | --- |
| 3 | u8, u8 | Serialized object flag 1 and class 0 |
| 5 | i32 | Sprite ID for this orientation and appearance |
| 9 | u8 | `0x60` enables mouseover outline and the extended flags |
| 10 | u16 | `0x0002` selects container records only |
| 12 | u8 | One container, the primary slot at index zero |
| 13 | i16 | N, positive byte length of the container type |
| 15 | N bytes | UTF-8 container type |
| 15 + N | boolean | Explored, true in this subset |
| 16 + N | i16 | Zero compressed item groups, an empty container |
| 18 + N | boolean | Whether the container has previously been looted |
| 19 + N | i32 | Capacity in game container units |
| 23 + N | 4 × i32 | Tile X, tile Y, signed floor Z, complete object-list insertion index |
| 39 + N | 2 × boolean | Neither special-object nor loose world-item membership |

The codec accepts only the following sprite, container and capacity combinations.
The client uses a numeric sprite lookup in `IsoSprite.getSprite`. For the base
definition file, `IsoWorld.getSpriteID` assigns 1,024 indices per one-based
tileset, starting at zero. Read-only inspection of Build 42.23.0 tile properties
found these movable single-square sprites without a grid position. The numbers
do not refer to inventory dictionary IDs or local loot profiles.

| Tileset | Tile ordinals | Sprite IDs | Container type | Capacity |
| ---: | ---: | ---: | --- | ---: |
| 94 | 16–19 | 95248–95251 | `cardboardbox` | 25 |
| 39 | 16–17 | 38928–38929 | `filingcabinet` | 15 |

`CellLoader.DoTileObjectCreation` and `IsoObject.createContainersFromSpriteProperties`
explain ordinary map objects. Remote loading instead reads the container record
and binds its parent and source square during `IsoObject.loadFromRemoteBuffer`.
The 32-bit index is restricted locally to 0–32767 for compatibility with
[removal](game-132-RemoveItemFromSquare.md#stationary-furniture). The receiver
inserts or appends as described above. If it cannot resolve the destination
square after preparing neighboring squares, placement stops. On success
`AddItemToMapPacket.processClient` refreshes neighboring properties, roof,
visibility, lighting, collision and pathfinding, then notifies the container
and object listeners.

Stacked boxes, occupied surfaces, multiple tiles or compartments, specialized
classes, nonempty contents and movement rules remain **UNVERIFIED**. A validated
record alone cannot establish that the square is loaded or the index is correct.
See [stationary removal and replay](game-132-RemoveItemFromSquare.md#stationary-furniture).

## Placing a small chest

The W978 pickup targets a `Small Chest`. Sprite IDs 95260–95263 have
faces S, E, N and W respectively, with container type `locker` and
capacity 10. They have `IsTableTop` and no blocking sprite flag.
`ISMoveableSpriteProps.placeMoveableInternal` creates an ordinary
`IsoObject` and adds it to the special-object list. For placement on
the floor alone the surface offset is zero. `IsoObject.getModData`
uses the base table and `IsoObject.save` includes it after the container.

The first 29 bytes use the class-0 layout above with extended flags
`0x0006` for one explored empty compartment and one table. At byte 29
the same 57-byte `itemCondition` table used by the crate path follows
directly. The 16-byte address starts at byte 86 and the final two flags
are true and false for special-object and loose-item membership. There
is no thumpable extension. The 104-byte reply remains **UNVERIFIED**.

## Placing a crate

For the [carried crate variants](game-125-AddInventoryItemToContainer.md#carried-crates)
the same class-18 placement as an undamaged cardboard box applies.
The verified base sprites have `solidtrans` and `IsTable`, no tabletop,
no custom entity script property, no facing and no tool requirement.
`GameEntityFactory.CreateIsoEntityFromCellLoading` requires an entity
script or a custom item to create additional components.
`IsoObject` builds the compartment from the sprite's container type and
capacity. The original sprite and its copy in the extension must agree.

| Sprite ID | Container type | Capacity | Maximum health |
| ---: | --- | ---: | ---: |
| 5136 | `crate` | 60 | 112 |
| 5139 | `crate` | 40 | 112 |
| 54307 | `smallcrate` | 25 | 30 |
| 193536, 193537, 193544, 193545 | `militarycrate` | 50 | 75 |

`ISMoveableSpriteProps.getObjectHealth` uses raw weight times the material
factor from `ISMoveableDefinitions`. Wood uses 1.5, MetalPlates defaults
to 1, and `IsoThumpable.setMaxHealth` takes an integer. The extension
starts at byte 23 plus the container type's byte length. The local item
count limit remains independent of the wire capacity.
**UNVERIFIED** on the wire, including successful client placement.

## Replacing an undamaged cardboard box

**UNVERIFIED** on the wire. This separate server-to-client placement uses
class 18, even when the box originally came from a class-0 map object.
In Build 42.23.0, `ISMoveableSpriteProps.placeMoveableInternal` treats the four
box sprites as solid obstructions. Each has `solidtrans` and `IsTable` but no
`IsTableTop`. The placement path creates an `IsoThumpable`, explores the new
compartment, adds the object through `IsoGridSquare.AddSpecialObject` and
calls `IsoObject.transmitCompleteItemToClients` for nearby observers.

The [source-derived codec](../../../crates/protocol/src/objects/furniture.rs)
supports only first placement of an intact generic moveable with no inherited
custom data, components, surface offset or damage. The first 35 bytes match
the cardboard box layout above except for class 18 at offset 4. The new
container has the looted flag clear and contains zero item groups.
`IsoThumpable.save/load` then contributes 97 bytes before the square address.

| Offset | Type | Field |
| ---: | --- | --- |
| 35 | u64 | `0x0000004001c000a8` selects maximum health, closed sprite, hit threshold, object data, full-square blocking, thumpable behavior and sound |
| 43 | i32 | Maximum health 20, current health defaults to the same value |
| 47 | i32 | Closed sprite ID, identical to the ID at offset 5 |
| 51 | i32 | One attacker required to deal damage |
| 55 | 57 bytes | One object-data entry mapping `itemCondition` to a two-entry table with `value` and `max` both 10 |
| 112 | UTF | Signed short byte length 18 and sound key `ZombieThumpGeneric` |
| 132 | 4 × i32 | X, Y, Z and insertion index, as above |
| 148 | 2 × boolean | Special-object membership true, loose world-item membership false |

The total length is 150 bytes. `getObjectHealth` uses raw pickup weight 20
and the default material multiplier of one from `ISMoveableDefinitions`.
`InventoryItemFactory` uses the generic moveable definition for these sprite
names. `Item.InstanceItem` initializes both condition fields to 10 for this
definition. Placement records this item condition separately from object
health. `KahluaTableImpl.save/load` uses i32 pair counts, tag 0 before UTF
keys, tag 2 before a nested table and tag 1 before each f64 value. The codec
writes `value` before `max` and accepts either key order.

The normal sound key from `SoundKey.ZOMBIE_THUMP_GENERIC` differs by one
letter from the omission check in `IsoThumpable.save`, so the sound is
present. The class-specific crate flag is independent of the primary
container created from sprite properties and remains clear here.

Picking up an already moved object can attach additional data through
`saveThumpableParameters`. That variant, customized objects and reconstruction
of live object order remain **UNVERIFIED**. The synthetic layout checks do
not establish which placement was observed in N.

## Wooden construction

The server sends a complete special object after first placement or
when introducing the current square to a new observer. Delivery is
reliable ordered on channel 1, as specified by `AddItemToMapPacket`.
The insertion tail always contains i32 X, Y, Z in tiles, i32 index in
the complete object list, true for special objects and false for world
inventory. `IsoObject.loadFromRemoteBuffer` inserts at indices from zero
through the current list length, appending otherwise. A sender must know
the actual ordinal, including every earlier insertion and removal.
Inserting before a curtain or another object shifts subsequent indices.

### Plank barricade

`ISBarricadeAction`, `BuildRecipeCode` and `IsoBarricade.AddBarricadeToObject`
create a separate object on the actor's side of an opening. On the host
square it follows the door or window immediately. On the opposite side
it precedes the first matching curtain or follows the last solid floor.
Without either landmark the client appends. For a north edge, the opposite
square is one tile north. For a west edge it is one tile west. The facing
always points back toward the opening.

| Offset | Network field |
| ---: | --- |
| 3 | Serialized flag 1 and class 27 from the object factory |
| 5 | Direction byte, north 0, west 2, south 4, east 6 |
| 6 | Slot count 4, including unused slots |
| 7 | Four i16 health values in insertion order, zero for unused slots |
| 15 | Two i16 zero values for metal sheet and bars |
| 19 | Special-object insertion tail, 18 bytes |

`IsoBarricade.save/load` uses this 37-byte form without a base sprite.
The client chooses one from the direction and remaining planks. Later
planks use [200](game-200-ObjectChange.md#wooden-barricade-state).

### Timber wall and frame

Build 42.23.0 `ISBuildIsoEntity` creates a thumpable. The
`BuildRecipeCode.fenceOrWall.OnCreate` handler places it immediately
after the last solid floor. A stage replacement first
[removes](game-132-RemoveItemFromSquare.md#removing-construction) the
old object. Corner posts are separate objects. The following projection
is for single-edge walls. Sprite IDs come from the corresponding
`SpriteConfig` west and north faces and the first tile-definition IDs.
Maximum HP is base plus the Woodwork level times the per-level increment.
`CraftRecipe.getHighestRelevantSkillLevel` considers XP awards as well
as prerequisites. These five scripts have zero bonus health.

| Script name | West | North | Base HP | Increment | Minimum level |
| --- | ---: | ---: | ---: | ---: | ---: |
| WoodenWallFrame | 91236 | 91237 | 50 | 20 | 2 |
| WoodenWallLvl1 | 82988 | 82989 | 450 | 20 | 2 |
| WoodenWallLvl2 | 82984 | 82985 | 550 | 20 | 4 |
| WoodenWallLvl3 | 82968 | 82969 | 650 | 20 | 6 |
| LogWall | 91216 | 91217 | 500 | 50 | 0 |

After the marker and ID, the reduced version-253 record follows the
readers in `IsoObject.load` and `IsoThumpable.load` in this order.

1. Serialized flag 1, class 18, i32 sprite ID, base flags 0x24 for
   outline and name, name flag 8 and a UTF script name with u16 byte count.
2. A big-endian u64 mask. Set 4 for north, 8 for nondefault maximum HP,
   16 for partial health, 32 for closed sprite, 131072 for dismantlable,
   262144 for plasterable level 3, 16777216 for thumpable, 33554432 for
   hoppable frame or log wall, and bit 38 for the generic sound.
3. Optional i32 maximum HP (default 500), optional i32 remaining HP
   (default maximum), i32 closed sprite ID and UTF `ZombieThumpGeneric`.
   The sound spelling differs from the omission test in `IsoThumpable.save`.
4. The 18-byte special-object insertion tail.

The server projects only its own typed state. Optional entity components,
Lua tables, salvage and crafting history are absent. [Health updates](game-197-SyncIsoObject.md#wooden-wall-health)
address an existing wall. **UNVERIFIED** on stock traffic for both
construction variants, including stage recognition and dismantling UI
without the optional components. Layout tests are source-derived.
