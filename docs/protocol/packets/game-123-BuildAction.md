# BuildAction

[Packet index](README.md#game-packets) · Game ID 123 · `86 00 7b` · **Both directions**

## Source-derived layout

The client requests construction. The server checks the reconstructed item and starts or rejects
the action. Server states 0, 2 and 3 reject, accept or complete it. Clients match the actor and
reference. No script is evaluated by this codec.

Fields after the three-byte envelope are big-endian.

u8 action reference, u8 state and i16 actor. State 2 adds i64 duration in milliseconds. States 0
and 3 end after the actor. A state 1 client request appends f32 tile X, Y, Z, bool north, UTF
sprite and a network table. The supported table contains UTF Type, optional UTF Name and a
nested Arguments table, with i32 counts and tags 1 (string) and 4 (network table). A client may
also send state 0 to cancel.

The reference Arguments table accepts up to 128 UTF keys, each tagged 1. Supported values
carry tag 0 (i32), 1 (UTF), 2 (f64), 3 (ordinary table), 5 (bool), 8 (PlayerID),
18 (ObjectInfo name) or 26 (list of item containers).

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

The ordinary table subset uses an i32 pair count and a u8 type before each key and value. Tags 0
and 1 carry UTF and f64 respectively. Values can also use 2 for a nested table or 3 for bool.
Local bounds are eight levels and 4096 pairs per table. The parser does not run scripts.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.BuildAction`, `BuildActionPacket`,
`Action.write, BuildAction.write, PZNetKahluaTableImpl.save`, `ConnectionPlayer.set`,
`KahluaTableImpl.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Building entities

The Build 42.23.0 build menu instantiates `ISBuildIsoEntity`. The normal
plank barricade context option goes through `ISWorldObjectContextMenu.onBarricade`
and the same class. `ISBuildingObject.tryBuild` and `ISBuildAction.start`
pass the location, orientation, cursor sprite and copied entity to
`createBuildAction`. `BuildAction.write` uses the constructor's parameter
names in order. `PZNetKahluaTableImpl.rawset` removes null values.

For these entities the outer keys are `Type` (1, `ISBuildIsoEntity`),
`Name` (1, unqualified entity name) and `Arguments` (4). The inner table
contains four ordered UTF keys. `logic` is never assigned as an instance
field under that name.

| Key | Tag | Value |
| --- | ---: | --- |
| character | 8 | PlayerID, i16 online ID and i8 local index 0 for the primary actor |
| objectInfo | 18 | UTF sprite configuration name matching Name |
| nSprite | 2 | f64 face selector 1 west, 2 north, 3 east, 4 south |
| containers | 26 | i32 count followed by that many tag 9 and ContainerID pairs |

The outer i16 actor is a connection slot. It differs from the embedded
online ID. The cursor sprite can be empty, as `ISBuildingObject.reset`
clears sprite names and `GameWindow.StringUTF.save` encodes null as a
zero length. The entity builds using the selected face from its own
sprite configuration. Do not select a free-form sprite supplied by the
client. The north field is the cursor flag. Use the actual face to find
the target, particularly for east and south placements.

`ISInventoryPaneContextMenu.getContainers` includes the player's own
inventory and nearby sources. `ContainerID.write` prefixes each reference
with a u8 type. Types 7 and 8 use i16 local slot, with an additional i32
item ID for type 8 (bag). Other types start with i32 X/Y and i8 level.
Types 1 and 3 append i16 body or object index. Type 2 appends a world
item ID. Type 4 appends two i16 indices, square object and container.
Types 5 and 6 append i16 vehicle and part, type 5 also appends i32
item ID. Type 9 appends a byte count and additional i32 X/Y pairs,
zero for a single floor source. The typed reader requires a root inventory
and limits sources to 64 and floor locations to 127 per source. These
are untrusted addresses. No list of selected planks, nails or hammer
instances is transmitted. The world owner selects and verifies all costs.

The client's `entity_woodenwallframe.txt` defines `WoodenWallFrame` with
west `carpentry_02_100` and north `carpentry_02_101`. It requires
Woodwork 2, a kept hammer, two planks and two nails. The recipe awards
20 Woodwork XP. `BuildRecipeCode.fenceOrWall.OnCreate` places the result
after the last solid floor, potentially shifting following ordinals.

The client's `entity_barricade_planks.txt` defines `BarricadePlanks`
with west, north, east and south faces `carpentry_01_8`, `carpentry_01_9`,
`carpentry_01_0` and `carpentry_01_1`, respectively. It requires a kept
hammer, one plank and two nails and awards 10 Woodwork XP.
`BuildRecipeCode.barricade.OnIsValidPlanks` and `OnCreate` resolve a
same-side object on the submitted square for west or north. For east
the target owns the west edge one tile east. For south it owns the
north edge one tile south. Both use the opposite side. There is no target
ordinal on this request. A receiving owner must verify the exact axis,
eligible closed door or window, free board capacity, current side and
access. It cannot infer a missing face from the entity name.

`BuildAction.getDuration` uses (200 − 5 × Woodwork level − 50 if Handy)
× 20 milliseconds for these two normal constructions. Acceptance is
private ID 123 state 2 with the duration. `ActionManager.update` writes
private ID 123 state 3 after success. All three server phases use reliable
ordered channel 1, the reference and the i16 online ID, with no request
table. A user stop goes through [121](game-121-GeneralAction.md).

**UNVERIFIED** stock request bytes, cursor sprite content, exact container
mix, and live construction timing. Tests in
[construction.rs](../../../crates/protocol/tests/construction.rs) use
source-derived requests. They do not record ID 123 capture coverage.

### Durable placement

See [construction and replay](../../CONSTRUCTION.md) for admission, live
collision and the selected wall and plank projections.

The SQLite owner compares the previous absolute edit at the physical
square and the complete owner inventory before publishing a replacement.
An opposite-side barricade uses the adjacent square as its key, retaining
the supporting object's original index and orientation. A reset admits
at most 65,536 changed squares. Startup checks the shape, floor, owner
edge, exact ordinal and health values against the embedded map. The same
transaction retires consumed instances or reserves one returned plank,
writes the inventory with the latest position checkpoint and changes
the map row. Failure rolls back all three effects. A committed deletion
of a built object can remove the row, while an absent base wall remains
an explicit removal until rebuilt.

Storage also checks the transition independently. Demolition spends and
returns nothing. A frame needs two planks and two nails and may occupy
an empty floor or a removed base wall. The client recipes
`entity_wood_walllvl1.txt`, `entity_wood_walllvl2.txt` and
`entity_wood_walllvl3.txt` each require two planks and four nails.
Their wooden predecessors are the frame or a lower wall level. Metal
frames are outside the supported set. On an opening only the final
board may change. One append spends a plank and two nails. One removal
returns one plank and preserves every earlier board's health. Neither
the supporting edge nor the physical side may change in place.

## Private refusal

`BuildActionPacket.processServer` changes the state to Reject before writing
the answer. `BuildAction.write` includes the sprite and table only for a
request. The server reply therefore contains exactly seven bytes including
the envelope. The payload is the original u8 reference, u8 state 0 and
the requester's i16 online ID. Delivery is reliable ordered on channel 1.
`BuildActionPacket.processClient` calls `ActionManager.setStateFromPacket`,
which matches the player and reference. `ActionManager.isRejected` then
reports rejection. The receiver needs no duration or building data.

For an unsupported construction, Ruzoid validates the complete request for local slot zero and
replies only to the same admitted session. The action reference shares the
timed counter with [122](game-122-NetTimedAction.md) and
[124](game-124-FishingAction.md). Busy inventory or window actions,
replays, client cancellations and malformed input receive no refusal.
Only a queued reply consumes the reference. No script runs, no materials
are removed and no world or inventory event starts. The refusal is
source-derived. Its live UI effect remains **UNVERIFIED**.
