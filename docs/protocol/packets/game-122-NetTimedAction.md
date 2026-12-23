# NetTimedAction

[Packet index](README.md#two-player-observations) · Game ID 122 · `86 00 7a` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| L | Client | 1 | 51 | 1 | RO-1 | 2105 | 2105 |
| M | Client | 3 | 51–70 | 3 | RO-1 | 9771 | 11659 |
| M | Server | 5 | 7–15 | 2 | RO-1 | 9772 | 11662 |
| N | Client | 33 | 51–2906 | 17 | RO-1 | 8155 | 40000 |
| N | Server | 49 | 7–15 | 2 | RO-1 | 8159 | 40012 |
| R | Client | 1 | 94 | 1 | RO-1 | 55 | 55 |

Reference: `PacketTypes.PacketType.NetTimedAction` and `NetTimedActionPacket`. Observed sizes are samples, not protocol limits.

## Timed action exchange

`Action` uses a byte action reference, a byte state and a signed i16
ConnectionPlayer. N11126 is a 51-byte request. N11131 is a 15-byte
acceptance. N9228 is a seven-byte completion. Accept (2) appends an
i64 duration, including a minus-one sentinel in the captures. Done (3)
ends immediately. [Cancellation](game-121-GeneralAction.md) uses ID 121.

`Action.set` advances a process-local byte counter, skipping zero.
`Transaction.set` uses its own independent counter for ID 120. M2330
and M9771 both use 1, N9638 and N9656 both use 7, and N9895 and N9910
both use 8. The byte can repeat across families and eventually within
one session. A transport retry is not a new operation. Neither the
byte nor the item instance alone is a persistent operation key.

For a request (1), `NetTimedAction` writes two UTF strings for type
and name and a `PZNetKahluaTableImpl` argument table. The name is empty
in every captured request. Strings have an
i16 byte length. Numeric fields use big endian. Tables use an i32
entry count, typed key and typed value for each entry. All observed
outer keys use tag 1 and a UTF string. The following value tags permit
bounded parsing without executing the action.

| Tag | Payload | Example |
| ---: | --- | --- |
| 1 | UTF string | N15671 |
| 2 | f64 | N28870 |
| 3 | Ordinary Kahlua table | N17065 |
| 5 | Boolean byte | N9656 |
| 6 | Player inventory ContainerID and i32 item ID | N8155 |
| 7 | NetObject type 1, i16 index, i32 X and Y, i8 Z | N15538 |
| 8 | PlayerID, i16 OnlineID and i8 player index | N11126 |
| 10 | PlayerID and i32 body part | N14498 |
| 13 | i32 X and Y, i8 Z | N39079 |
| 27 | Null with no additional fields | N9656 |

Ordinary tables have their own tags. String keys use tag 0. Values
observed here are UTF strings (0), f64 (1), tables (2) and booleans (3).
Ruzoid permits up to eight outer entries and two ordinary table levels
of up to 64 entries each. The largest N requests include fragmented
envelopes completed in N39079, N39861 and N40000. Only reassembled
messages are decoded. These checks do not authorize actions or evaluate Lua.

## Unequipping one inventory item

R55 and the separate local services recording (frames 608, 2575 and
3324) contain 94-byte `ISUnequipAction` requests on reliable ordered
channel 1. The first seven bytes select ID 122, a nonzero action byte,
state 1 and local slot 0. The type is followed by the empty name and
four entries. Their order matters because `NetTimedAction.parse`
uses the argument values in iteration order.

| Key | Tag | Payload | Value offset in the envelope |
| --- | ---: | --- | ---: |
| `character` | 8 | i16 OnlineID of the sender and i8 local index 0 | 43 |
| `item` | 6 | Inventory type 7, i16 local slot 0 and i32 item ID | 54 |
| `maxTimeInit` | 2 | f64 50.0 | 76 |
| `reason` | 27 | Null, no bytes | 94 |

The verified decoder binds the nested player to the authenticated
OnlineID (0 and 4 observed) and accepts exactly these arguments.
The simulation must also resolve the item against the sender's worn
or equipped instances before starting and before committing. Removing
a garment leaves the instance in inventory. A cancellation must match
both the session and action reference.

T607 and T827 confirm that the official server accepts both requests
with a 1000 ms duration (T610 and T828). In each case the stock server
sends [clothing](game-017-SyncClothing.md), [layer state](game-018-SyncVisuals.md)
and [empty hands](game-019-Equip.md), followed by Done (T630 and T850).
These observations apply to the two tested garments and empty hands.

`ISUnequipAction.isValid` accepts a worn item or an item held in either
hand. The normal inventory menu uses the same 50.0 and null reason
for an ordinary hand removal. Completion clears all matching hand
references, preserving any other held item, and sends
[Equip](game-019-Equip.md). A hand-only change does not remove an
inventory record or a worn layer.

The drop path in `ISInventoryPaneContextMenu` and placement path in
`ISPlace3DItemCursor` request an initial time of 1.0 and supply the
reason string `drop` or `place`. With tag 1 and a UTF byte count the
resulting requests are 100 or 101 bytes. This requests unequipping only.
The subsequent transfer still requires its own authority checks.
**UNVERIFIED** — live traffic for these short actions and release of
held starter garments.

## Wearing one inventory item

T731 and T921 are 60-byte client requests. Both use a nonzero reference,
state 1 and primary slot zero on ordered channel 1. UTF `ISWearClothing`
and an empty UTF name precede a big-endian i32 count of two. Both keys
use string tag 1. Offsets include the game envelope.

| Key | Tag | Value | Start |
| --- | ---: | --- | ---: |
| `character` | 8 | i16 actor OnlineID and local index byte zero | 42 |
| `item` | 6 | Inventory type 7, i16 local slot zero and i32 instance ID | 53 |

The instance occupies bytes 56–59. There is no client duration, type,
body location or item record. T731 references the item just restored by
[T699](game-125-AddInventoryItemToContainer.md). T921 references the
item removed from worn equipment by T827. The official server accepts
both for 1000 ms (T733 and T924), sends updated clothing and layer state
on ordered channel 0, and sends Done on ordered channel 1 (T747 and T946).
There is no cross-channel ordering guarantee. The client does not send
a new clothing list to request the change. The server must resolve the
item from its own inventory before applying a wear change.

In W814 and W907 the primary player (OnlineID 0) requested a long skirt
and then denim shorts with references 2 and 3. Both use the same two-key
layout. The server resolves [exclusive locations](game-017-SyncClothing.md)
in the staged inventory before committing the action. Cancellation
leaves the previous outfit intact. The [regression test](../../../crates/protocol/tests/inventory.rs)
uses the captured requests with replacement instance IDs.

## Equipping a hand item

N9656 and N9910 are 129-byte `ISEquipWeaponAction` requests. The same
empty name precedes six ordered entries. The first three arguments
have the same types and values as the unequip form apart from actor
and item identity. They are followed by `primary` (tag 5, true),
`twoHands` (tag 5, false) and `alwaysTurnOn` (tag 27, null).
The instance matches the [addition](game-125-AddInventoryItemToContainer.md)
at N9649 or N9906 and the subsequent [Equip](game-019-Equip.md).
The 50.0 input produced a 20 ms Accept for each weapon.

T1146, T1723, T1787, T2056 and T2885 have the same 129-byte form,
including the initial value 50.0. The official server accepts each
for 1000 ms, updates [both hand slots](game-019-Equip.md), then
sends Done. The instance occupies bytes 61–64. Both hand flags are
one-byte booleans. The following table lists the observed combinations.

| Frames | `primary` at 99 | `twoHands` at 112 | Result |
| --- | ---: | ---: | --- |
| T1146, N9656, N9910 | 1 | 0 | Primary hand |
| T1723, T1787, T2056 | 0 | 0 | Secondary hand |
| T2885 | 0 | 1 | Both hands refer to the same instance |

T1787 moves the existing primary instance to the secondary hand.
T1804 shows that the primary is cleared and the previous secondary
item is displaced. An equipment request carries no item fields and
cannot grant ownership.

`ISEquipWeaponAction.complete` clears the other hand when moving a
single item between hands or replacing a shared item. Equipping two
different one-handed items preserves the unaffected slot. The two-hand
form replaces both references with the same instance. Completion sends
the resulting hand state. The action can also remove worn clothing
before moving it into a hand. Additional rules for heavy items,
attached items and weapon types are outside the starter item subset.

**UNVERIFIED** — both flags true, non-null lighting options and a
wearable item used as a hand item.

## Moving stationary furniture

The Build 42.23.0 furniture cursor queues `ISMoveablesAction` after
walking into reach and preparing any tools. Picking up and placing are
separate timed actions. Rotation uses one reference. The furniture
operation itself does not use [ItemTransaction](game-120-ItemTransaction.md).
The client sends a state-1 request with an empty name and eight ordered
string keys. `NetTimedAction.set` reads the constructor parameters in
order, substituting tag 27 for absent values.

| Key | Tag | Value for the ordinary single-tile cursor path |
| --- | ---: | --- |
| `character` | 8 | Authenticated OnlineID and local slot zero |
| `square` | 13 | Source tile for pickup or rotation, destination for placement |
| `mode` | 1 | `pickup`, `rotate` or `place` |
| `origSpriteName` | 1 | Original sprite key before choosing the target facing |
| `object` | 7 or 27 | Type 1, nonnegative i16 square object index and matching tile for pickup or rotation. Null for placement |
| `direction` | 1 or 27 | Selected sprite face (`N`, `W`, `S` or `E`), null without a matching face |
| `item` | 6 or 27 | Primary inventory instance for placement. Null for pickup or rotation |
| `moveCursor` | 3 | Client cursor state in an ordinary table. Validate its bounds and discard it |

The [sanitized samples](../../../crates/protocol/tests/fixtures/README.md)
`equipment/object.bin` (N39079) and `equipment/inventory.bin` (N39861)
retain matching lengths, tags and field order, including a 48-entry
cursor table in each. Their type, keys, mode, sprite and direction text
were replaced. A six-byte mode cannot distinguish pickup from rotation.
The [source-derived tests](../../../crates/protocol/tests/moveables.rs)
exercise these structures without additional coverage credit.

V600 and V1158 are 956-byte pickup requests from the stock client to
Ruzoid. Both use local slot and OnlineID zero, object index 1 and null
direction and item arguments. V600 selects `furniture_storage_02_17`
at (15438, 2908, 0) with reference 9. V1158 selects
`furniture_storage_02_19` at (15443, 2907, 0) with reference 12.
Both tiles have a road marking attached to the floor, which consumes
no object index. The test server declined both requests (V604, V1160).
These samples establish the request format only. They do not prove
either box was empty or that the client accepted a move.

W978 is a 959-byte pickup from the same unmodified client. It targets
`furniture_storage_02_28` at (15443, 2908, 0), object 1, reference 4.
The direction has tag 1 and a one-byte UTF value `S`. For the four
small chests Ruzoid requires the exact original orientation on both
pickup and placement. A selected rotation cannot replace the original
object identity. The other three faces are **UNVERIFIED** on the wire.

Ruzoid's `Furniture::decode` limits sprite keys to 1–256 ASCII letters,
digits or underscores. It requires a cardinal face for rotation and
discards the bounded cursor table. These are local restrictions.
The base duration before time adjustments is 50 units for rotation
and 100 for pickup or placement without a tool definition. Tools,
weight and skill can alter the latter. One unit represents 20 ms.

For ordinary furniture, require reach on the same floor, permission,
an eligible sprite, the actual object at that index and all relevant
tool, skill, capacity and placement checks. `IsoObject.isObjectNoContainerOrEmpty`
rejects an unexplored compartment even if its item list is empty. Every
compartment must be explored and empty, and components must also report
empty. The cursor checks this for pickup and sprite-face rotation.
The rotation helper internally forces removal and placement, so recheck
these conditions before committing. Placement looks up a matching
`Moveable` in the inventory root outside both hands. Bind the item ID
and sprite to the same owned instance. Never infer ownership, inventory
contents or a valid destination from cursor data.

After Accept, the ordinary successful, unbroken single-tile path calls
the following senders during completion. This is source order, with
no guarantee across delivery channels.

* Pickup creates the carried item, sends [125](game-125-AddInventoryItemToContainer.md)
  to the actor and removes the world object with [132](game-132-RemoveItemFromSquare.md)
  for nearby clients.
* Placement creates the faced object and marks its newly created
  containers explored. It sends [129](game-129-AddItemToMap.md) for
  the complete object to nearby clients and [126](game-126-RemoveInventoryItemFromContainer.md)
  for the consumed item to the actor.
* Rotation runs pickup then placement on the same tile, skipping the
  break test. The temporary item belongs to that one operation.

`ActionManager.update` sends Done after successful completion. The
reference Lua wrapper can return success even when an inner operation
did nothing. An unsupported operation must receive a rejection instead
of a false success. The carried item can include custom container names,
condition and component state. An ordinary `Moveable` saves its world
sprite and a light flag after common item data. The placed object is
distinct from the loose floor item variant of ID 129.

Sources include `ISMoveableCursor`, `ISMoveablesAction`,
`ISMoveableSpriteProps`, `PZNetKahluaTableImpl`, `Moveable.save`,
`GameServer.RemoveItemFromMap` and `IsoObject.transmitCompleteItemToClients`.
**UNVERIFIED** — literal placement and rotation requests, successful
furniture responses on the wire,
multi-tile pieces, breakage, custom items, complete placed object records,
and persistence of moved containers across client chunk reloads.

## Crafting observation

T4842 is a 339-byte `ISHandcraftAction` request for `Base.RipClothing`.
It has an empty name and ten string keys. Additional tags come from
`PZNetKahluaTableImpl.save` and `.load`. Tag 4 nests another network
table. Tag 9 is a [ContainerID](game-120-ItemTransaction.md), tag 25 a
UTF recipe name and tag 26 an i32 count followed by typed list entries.

| Key in request order | Tag | Value observed in T4842 |
| --- | ---: | --- |
| `character` | 8 | Primary player |
| `craftRecipe` | 25 | `Base.RipClothing` |
| `containers` | 26 | Six tag-9 container references |
| `isoObject` | 7 | Indexed object on a square |
| `craftBench` | 27 | Null |
| `manualInputs` | 4 | Numeric key 0.0 mapped to a one-item list |
| `items` | 26 | One tag-6 inventory reference matching that input |
| `recipeItem` | 27 | Null |
| `variableInputRatio` | 2 | 1.0 |
| `eatPercentage` | 2 | 0.0 |

T4845 accepts reference 16 for 4000 ms. T4909 delivers eight separate
69-byte [additions](game-125-AddInventoryItemToContainer.md), a 12-byte
[removal](game-126-RemoveInventoryItemFromContainer.md) of the specified
input, then Done. The order of these messages does not establish a
storage transaction boundary. **UNVERIFIED** — general recipe yields,
skill checks, partial input consumption and failure responses.
Ruzoid does not decode or execute this action.

## Result identity and time

`ConnectionPlayer` translates the requesting local slot to the server's
OnlineID. The client matches results to the player and action reference
in `ActionManager.setStateFromPacket`. N34796 and N34985 both request
slot 0. N34798 and N34988 accept with OnlineID 4 and respective durations
−1 and 200093. Both result phases use the OnlineID and go to the
initiating client on reliable ordered channel 1. The i64 is present
only in Accept. N9660/N9673 and N9914/N9919 show Accept (20) and
Done for weapon equip.

`Action.setTimeData` and `ActionManager` use server milliseconds.
`NetTimedAction.getDuration` uses the action's adjusted duration times
20, preserving −1 as a special case. A client-supplied initial value
does not determine the final duration. Ruzoid can choose a bounded
nonnegative duration in milliseconds as server policy, include it once
in Accept, and use that same interval for the simulation deadline.
On successful completion send Done without a suffix. Use a monotonic
clock for scheduling. The time between captured packets includes tick
and transport delay.

## Server rejection

A policy veto consumes the validated timed reference for this session
even if the refusal cannot be queued. A replay cannot obtain a second
decision. A client cancelling an accepted, unfinished action is a
different case and does not settle a committed reference.

U1039 and U1074 are `ISUnlockVehicleDoor` requests. U1041 and U1076
accept them for 20 ms. U1043 and U1078 then reject references 34 and 35
on reliable ordered channel 1. This is a seven-byte server ID 122, with
a u8 reference, state byte 0 and the actor's i16 OnlineID. There is no
duration, status text or other suffix. The client matches the pending
reference and player, enters the rejected state and receives no Done.

`ActionManager.update` emits this shared response after a timed action
fails. `NetTimedActionPacket.processServer` also uses the same writer
for an invalid request before starting it. `ActionManager.setStateFromPacket`
recognizes the state independently of the action type. This is distinct
from [client cancellation](game-121-GeneralAction.md) and does not
establish the refusal layout for [transfers](game-120-ItemTransaction.md).

**UNVERIFIED** — replacement of an occupied location, different character
modifiers, other argument tags and a garment-specific refusal on the wire.

[Fixture tests](../../../crates/protocol/tests/equipment.rs) ·
[Garment actions](../../../crates/protocol/tests/equipment_actions.rs) ·
[Hand selection](../../../crates/protocol/tests/hands.rs)
