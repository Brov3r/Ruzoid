# NetTimedAction

## Demolition and barricades

See [construction and replay](../../CONSTRUCTION.md) for Ruzoid's
supported slots, resource checks and committed world effects.

`ISDestroyCursor` queues `ISDestroyStuffAction` for ordinary sledgehammer
work. This is separate from the privileged
[139](game-139-SledgehammerDestroy.md) path. `NetTimedAction.set` reads
the constructor's parameters in order. For the primary client request
the common header has a nonzero reference, phase 1, i16 local slot zero,
UTF action class and empty UTF name. An i32 argument count follows.
Each key uses tag 1 and UTF. The first two entries are `character`
(tag 8, i16 online ID and i8 local index 0) and `item` (tag 7, present
NetObject with marker 1, i16 object ordinal, i32 X/Y, signed i8 Z).
Here `item` identifies a map object. No hammer or material IDs occur.

* `ISDestroyStuffAction` adds `cornerCounter`, tag 2 f64, −1 for the
  whole object or 0 west and 1 north for a wall direction. Its client
  tests a usable sledgehammer and distance at most 1.6 tiles from
  the target center on each axis. The ordinary duration starts at
  300 − 10 × Strength level action units.
* `ISBarricadeAction` adds `isMetal` and `isMetalBar`, both tag 5.
  False/false means plank. At most one may be true. The legacy action
  uses 100 − 5 × Woodwork for a plank or 170 − 5 × MetalWelding for
  metal, less 20 for Handy. This constructor appears in the client action
  tests. The regular barricade menu uses
  [the entity build request](game-123-BuildAction.md#building-entities).
* `ISUnbarricadeAction` has only the two common arguments. The side
  depends on the actor. A wooden board requires a removal tool and a
  current board on that side. The ordinary duration starts at
  200 − 5 × Woodwork, less 20 for Handy.

`NetTimedAction.getDuration` adjusts action units before multiplying by
20 milliseconds. As for other timed requests the private server phase is
Reject (0), Accept (2 plus i64 milliseconds) or Done (3), with the original
reference and i16 online ID. No object change follows from merely decoding
the request. `LuaManager.removeAction` normally sends
[121](game-121-GeneralAction.md) to stop. The state-zero branch of
`NetTimedActionPacket.processServer` is also distinct from a new request.
Evidence includes the named Lua constructors, `ISWorldObjectContextMenu`,
`PlayerID`, `NetObject`, `NetTimedActionPacket` and `ActionManager`.
**UNVERIFIED** actual request bytes for these three variants, compensation
and complete live effects. [Tests](../../../crates/protocol/tests/construction.rs)
use source-derived requests and captured shared phase replies only.

## Applying a rag to oneself

Solo treatment frame 16 is a 106-byte request from the unmodified
42.23.0 client after a right forearm injury. It uses action 3, state 1,
primary slot zero, UTF `ISApplyBandage`, an empty UTF name and i32 count
five. As in the other action tables, each key is tag 1 plus a UTF string.

| Key | Tag | Value | Offset of value |
| --- | ---: | --- | ---: |
| `character` | 8 | i16 OnlineID and local index zero | 42 |
| `otherPlayer` | 8 | Same player and index | 60 |
| `item` | 6 | Inventory kind 7, i16 local slot zero and positive i32 instance ID | 71 |
| `bodyPart` | 10 | Same player and index followed by i32 anatomy index, here 3 | 90 |
| `doIt` | 5 | Boolean true for application | 105 |

`ISApplyBandage.new`, `isValid`, `getDuration` and `complete` establish
the ownership test, patient, task length and effects. The duration is
120 minus four times the Doctor level, in action units. Ruzoid uses
20 ms per unit. Running interrupts the action. `ISApplyBandage.new`
sets `stopOnWalk` for indices after Groin. An accepted position change
interrupts an unsubmitted foot dressing or removal in Ruzoid.
The [sanitized request](../../../crates/protocol/tests/fixtures/equipment/apply-bandage.bin)
names an item instance, never its script type. The client's normal item
definition identifies the Rag icon as `Base.RippedSheets`, with
`CanBandage` true and `BandagePower` 2.

Ruzoid accepts only self-treatment of a bleeding
[window injury](game-167-PlayerDamage.md#bare-handed-window-strike) or
[foot wound](game-167-PlayerDamage.md#loose-glass-underfoot).
An unequipped clean rag must belong to the primary root inventory. The
tick owns admission and cancellation. The worker rechecks the exact
inventory, consumes the rag and saves the dressing and experience in
one transaction. On success the owner receives [removal](game-126-RemoveInventoryItemFromContainer.md#self-treatment),
[body](game-167-PlayerDamage.md#rag-dressing), [experience](game-172-PlayerXp.md#first-aid-experience)
and, for hemophobia, [the script's stat delta](game-027-SyncPlayerStats.md#action-triggers)
and [panic](game-168-PlayerStats.md#panic-after-self-treatment)
before Done is queued. A failed or cancelled action spends no item or XP.
Other patients and dirty or disinfected items are
**UNVERIFIED**. Timed reply and cancellation framing are described below.

The [single-client check](../SOLO.md) also uses this exchange for a
self-applied rag. The actor owns the item and is the only allowed patient.
A running report interrupts the action before submission. An accepted
action shares the inventory reservation, deadline, cancellation and
durable completion path with other timed item changes.

## Removing a rag

Solo removal frame 12 is a complete 99-byte request, reference 1 on
ordered channel 1. The same `ISApplyBandage` table has five keys in
the same order. The `item` value is tag 27 with no data. `bodyPart`
now starts its value at offset 83 with the owner's i16 ID, zero local
index and i32 limb index 3. `doIt` at offset 98 is false. An item and
a false flag, or an absent item and a true flag, are invalid combinations.
The [client fixture](../../../crates/protocol/tests/fixtures/equipment/remove-bandage.bin)
contains no account fields.

`ISApplyBandage.isValid` and `complete` check the existing dressing and
instantiate its stored type before uncovering the wound. The server
authorizes only its own still-clean rag on the requesting survivor.
It chooses the replacement identity and commits the inventory addition
and exposed injury in the same transaction. The duration and cancellation
follow the application path. A successful removal sends a private
[addition](game-125-AddInventoryItemToContainer.md#removed-dressing),
body correction, any required panic correction and Done. Worn-out and
disinfected dressings remain **UNVERIFIED**.

## Building window request

The 2026-12-26 single-player Ruzoid window run, frame 77, contains a
complete 81-byte client `ISSmashWindow` on choosing Smash Window from
outside. Frame 74 starts and cancels [`ISWaitWhileGettingUp`](../../../crates/protocol/tests/fixtures/equipment/wait-standing.bin) separately.
No 89 or 137 followed the unsupported request. `ISSmashWindow.start`
initiates the character animation. `SmashWindowState` excludes the
multiplayer client from applying the impact locally. The Lua action's
`complete` and `getDuration` describe a building impact and 35 time units.

After the standard client request header (nonzero u8 action, state 1,
i16 local slot zero) come the UTF action type, empty UTF name and i32
argument count three. Each entry starts with type 1 and a UTF key.

| Key | Tag | Value |
| --- | ---: | --- |
| `character` | 8 | i16 authenticated OnlineID and local index byte zero |
| `window` | 7 | kind 1, i16 square object index, i32 X and Y in tiles, signed byte Z |
| `vehiclePart` | 27 | Absent, no payload |

Ruzoid reserves the [pane and landing](game-089-SmashWindow.md#ruzoid-policy)
under the same ownership checks as a paired report. It uses the common
ordered channel 1 Accept, Done and rejection forms. The local base
duration is 700 ms (35 times 20 ms). An accepted action can be
[cancelled](game-121-GeneralAction.md) until SQLite submission. Only
commit permits Done and reliable 89, with 137 for clear ground. Vehicle
glass and client response to a late refusal are
**UNVERIFIED**. See the [request test](../../../crates/protocol/tests/window_action.rs).

In the separate 42.23.0 loopback observation, frame 1531 requested an
impact on index 3 at (10720,10630,0). Frame 1534 accepted reference
144 for 700 ms. Frame 1544 sent 89. Frame 1546 carried Done and 137
at (10719,10630,0), followed by the client's 137 in frame 1547.
This confirms the advertised duration and a west landing. It does
not establish cross-channel delivery order or actor position.

On the next stock-client run, the pane menu changed from Smash Window
to Remove Broken Glass and Climb Through. Health showed a scratched,
bleeding right forearm after the committed bare-handed impact.

On the next test with a rag equipped in the secondary hand the client
still requested the same building action three times. Each was followed
by [121](game-121-GeneralAction.md). The window was also over an occupied
landing. The cancellations alone cannot identify the failed check.
`ISSmashWindow.complete` tests both hands for a `HandWeapon` when deciding
whether to injure the actor. A clean rag is a ComboItem and does not
protect the wearer. Ruzoid accepts empty hands and canonical plain items,
retains the exact hand references until commit and preserves the held
items. Weapons and other held record types remain **UNVERIFIED**.

## Window above a bed

Three 81-byte requests from the solo Build 42.23.0 client on Ruzoid
used action references 59, 61 and 63. Each targeted kind 1, index 2,
(10758, 10267, 0) with no vehicle part. Each was followed by a matching
121. These requests establish the address, without proving completion.
The base map shows a west frame, attached overlays and a closed west
pane. The non-diamond floor overlay attaches to the existing floor
under `CellLoader` and consumes no object slot. The opposite square
contains a bed and a curtain.

The [pane-only outcome](game-089-SmashWindow.md#pane-over-a-bed)
requires the actor on the host at approval and submission. A matching
cancellation before the write releases the reservation without applying
the impact. Client acceptance of a completed impact here is **UNVERIFIED**.

## Choosing the side of a building window

The extra session also supplied references 78 and 121. The addresses
were (10766, 10273, 0) index 3 and (10774, 10275, 0) index 2. At the
first square a rug precedes the frame. The curtain at index 4 is a
different object. Both requests have a matching cancellation. The final
position checkpoint was west of the second pane. It cannot prove the
actor's position at the instant of either request.

There is no landing or side field in 122. Bind the exact object index
and one of the two tiles touching the pane to the admitted player.
Choose the [glass destination](game-137-AddBrokenGlass.md#direction-and-occupancy)
across the boundary. Recheck the same player, tile and hand identities
on the tick before the SQLite write. A pending strike from either side
reserves the same pane. A cancellation or side change before submission
cannot publish the injury or either map message. The opposite-side
completion and alternate indices are **UNVERIFIED** on a live client.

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

### Replacing a worn garment

The 2026-12-26 extra solo run transferred ankle socks from a dresser
to a player already wearing another pair. The next 60-byte action
(reference 113) matches W814 apart from the reference and the owned
instance ID. The first Ruzoid build rejected the occupied location.
`ISWearClothing.complete` calls `setWornItem`. The client implementation
of `WornItems.setItem` displaces the prior occupant of a single-item
location. `shared/NPCs/BodyLocations.lua` marks bandages, wounds and
zombie damage as multi-item slots. None belongs to the starter wardrobe.

Ruzoid stages the displacement and replacement in one validated inventory
before the wear decision. Keep both instances, including any contents.
Only commit publishes the resulting [worn list](game-017-SyncClothing.md)
and [layers](game-018-SyncVisuals.md) followed by private completion.
The stock client's rendering of this correction remains **UNVERIFIED**.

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

## Equipping construction tools

`ISEquipWeaponAction.new` clears the two-hands flag for a one-handed
weapon and forces it for `RequiresEquippedBothHands`. The client
`ISDPadWheels` path also supplies primary true with the item's
two-handed flag. The wire combination true/true is **UNVERIFIED** in
captures. The server permits it only after resolving an owned root
Crowbar, Plank, Sledgehammer or Sledgehammer2. The timer, actor,
reference, argument types and null light argument retain their previous
checks. A Hammer can occupy one hand. Crowbar and Plank allow one or
both. Each sledgehammer requires both. Invalid replacements leave the
previous hands unchanged. The resulting [ID 19](game-019-Equip.md#held-construction-tools)
uses the original inventory identity.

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

For supported furniture Ruzoid applies the same
[interaction range](game-134-RequestItemsForContainer.md#interaction-range)
to pickup and placement. Static edges belong to the current square, while
the identity of movable storage follows its original address. Picking up
an object cannot remove a wall or create a new one.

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
The [solo cotton request](#ripping-clean-cotton) confirms the same
ordered keys and manual-input layout against Ruzoid.

## Ripping clean cotton

On 2026-12-26 the stock 42.23.0 client sent an unequip action in
frame 75, followed by a 366-byte `ISHandcraftAction` in frame 103
for an unequipped polo shirt. Both used reliable ordered channel 1.
The [sanitized request](../../../crates/protocol/tests/fixtures/equipment/rip-cotton.bin)
identifies `Base.RipClothing` and eight search hints. They comprise
primary inventory, six object containers and a final type 0
(`ContainerID.ContainerType.Undefined`) at offset 194. The latter has
no payload. The object hint is tag 7 with NetObject type 1. The repeated
i32 input IDs begin at offsets 272 and 293. The earlier server build
did not complete the action. This recording proves only the request.

The next local run restored the same unequipped polo at the saved kitchen
position. The stock client completed Rip Clothing and showed `Rag (2)`.
The worker committed one consumption and two output instances. The
player moved one to the adjacent cupboard and took it back. The two
instances survived the next database startup. Other cotton types and
alternative output counts have not all been tested in the live client.

`RecipeCodeOnCreate.ripClothing`, `BloodClothingType.getCoveredPartCount`,
`ClothingRecipesDefinitions` and the client's `RipClothing` declaration
establish the pristine cotton path. Require a non-worn item tagged
`base:ripclothingcotton`. The output is clean `Base.RippedSheets`.
For the supported garments, draw between two and the sum of covered
parts inclusive. Add half the integer Tailoring level rounded down,
capped at the garment's part count. A pristine polo covers five parts.
No supported cotton garment has the buckle tag. The normal duration
is 4000 ms, matching T4845. Ruzoid creates separate pristine items.

In a subsequent solo run the returning character successfully ripped
a polo and saw Rag (2). The client transferred one rag to a cupboard
and back. The [pair request](game-120-ItemTransaction.md#two-rags-in-one-transaction)
then named both results. **UNVERIFIED** — the exact item fields in
T4909, filter-life mod data and dirty, patched or damaged inputs.
Ruzoid does not synthesize arbitrary mod data or invoke game callbacks.

## One-input handcraft requests

`NetTimedAction.set`, `ISHandcraftAction.new`, `FromLogic`,
`PZNetKahluaTableImpl.save/load` and `ContainerID.write` establish the
following constraints on the ten ordered arguments above. After each
string key, list tag 26 precedes an i32 element count. Each element
has its own tag. The nested network table begins with an i32 entry count
and uses the same tags for both keys and values.

* The player must match the sender's OnlineID and local slot zero.
  Recipe names use the full script key including `Base.`.
* The search list contains tag-9 container IDs. Ruzoid bounds this list
  to 32 entries. Primary inventory (7) carries an i16 zero, a carried bag
  (8) adds an i32 instance, and ordinary object storage (4) carries the
  tile and two nonnegative i16 indices. Floor storage (9) supplies the
  tile, a u8 count and that many i32 X/Y pairs. The local limit is nine
  additional pairs. Type 0 is an empty search hint, as seen in frame 103.
  Neither this list nor an optional type-1 NetObject
  supplies ingredients or permission to access the world.
* `craftBench` and `recipeItem` must be null. The manual-input table has
  exactly one entry with a tag-2 f64 key 0.0, followed by a tag-26 list
  of one tag-6 item in primary inventory. The `items` list repeats the
  same instance. Require exactly 1.0 and 0.0 for the final two doubles.
  The caller still checks current ownership, item type, hands and capacity.

The client script `generated/recipes/recipes.txt` describes
`Base.CraftSheetRope` (one `Base.Sheet` to one `Base.SheetRope`) and
`Base.UntieSheetRope` (the reverse). Both are in-hand recipes with base
time 50. The normal unadjusted duration is 5000 ms, from
`ISHandcraftAction.getDuration` multiplying by five and the 20 ms unit
in `NetTimedAction`. The client may cancel with
[GeneralAction](game-121-GeneralAction.md). The common rejection path is
[below](#server-rejection). For a successful in-hand action
`ISHandcraftAction.performRecipe` adds the output before processing
destroyed items. It then records ingredient counts on a single result.

The additional plain-box cases use the one-input declarations in
`generated/recipes/recipes_packing.txt` and `recipes_ammunition.txt`.
All names in the table are in the Base module. Counts are individual
output instances. They do not multiply the output script's spawn count.

| Recipe | Input | Output | Count | Base duration in ms |
| --- | --- | --- | ---: | ---: |
| OpenBoxOfFishingHooks | FishingHookBox | FishingHook | 10 | 500 |
| UnpackBoxOfAdhesiveBandages | AdhesiveBandageBox | Bandaid | 24 | 5000 |
| UnpackTongueDepressors | TongueDepressorBox | TongueDepressor | 20 | 500 |
| OpenBoxOfShotgunShells | ShotgunShellsBox | ShotgunShells | 25 | 1500 |

Ruzoid accepts only a matching unheld, unworn input in the
authenticated root inventory. The output must fit the 32-instance
inventory limit including descendants. The server stages pristine
results without ingredient mod data and never drops overflow. It
commits the changed character, instance reservations and a single
[history update](game-028-SyncPlayerFields.md#completed-handcraft) together before
sending [additions](game-125-AddInventoryItemToContainer.md#craft-results),
[the removal](game-126-RemoveInventoryItemFromContainer.md#craft-input)
and Done on ordered channel 1. Cancellation before submission consumes
the reference without changing ownership. An unsupported recipe with
a structurally valid request receives the common rejection.

**UNVERIFIED** — live envelope variants for these recipes, resulting
ingredient metadata on reconnect and UI behavior. The observations for
T4842 and T4909 concern ripping clothing. A source-derived regression
does not count as a new packet capture.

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

## Curtain, pane and radio requests

The stock client sent these reliable ordered requests during the solo
action and extra action runs. The counts in the first two columns identify
the saved client envelopes for ID 122 within each run. These are capture
ordinals, independent of the action reference. The second run repeated
the first three forms byte for byte outside that reference.

| Solo | Extra | Type | Bytes | Ordered table keys and value tags | Player value | NetObject value |
| --- | --- | --- | ---: | --- | ---: | ---: |
| 9 | 10 | `ISOpenCloseCurtain` | 69 | character 8, item 7 | 46 | 57 |
| 10–13 | 1–4 | `ISRadioAction` | 104 | mode 1, character 8, device 7, secondaryItem 27 | 62 | 75 |
| 15 | 8 | `ISOpenCloseWindow` | 70 | character 8, object 7 | 45 | 58 |
| — | 12 | `ISRemoveSheetAction` | 70 | character 8, item 7 | 47 | 58 |

Offsets include the three-byte envelope. The header has a nonzero u8
reference, state 1, i16 local slot zero, UTF type, empty UTF action name
and big-endian i32 field count. Each key begins with tag 1 and a UTF
name. The value begins after its tag. Tag 8 is the character's i16
OnlineID and i8 local index zero. Tag 7 is a stationary NetObject,
kind 1, i16 nonnegative index in the square's object list, i32 X and
Y in tiles and i8 floor. The `item` arguments here identify map objects.
The radio mode is UTF `ToggleOnOff`, and the final tag 27 denotes a
null secondary item without payload. Both curtain operations name the
same object, distinct from the window index at the same square.

`NetTimedAction.set`, `PZNetKahluaTableImpl`, `PlayerID`, `NetObject`
and the client constructors establish these fields. The client actions
also clarify which effects require more than the request.

* `ISOpenCloseCurtain.complete` chooses the interaction according to
  the target class. `ISRemoveSheetAction.isValid/complete` checks the
  object and curtain before attempting removal. A separate
  [sound request](game-177-PlaySound.md#curtain-removal-cue) cannot
  establish that a sheet entered inventory.
* `ISOpenCloseWindow.perform` chooses the opening or closing transition
  from the pane's current state. The request supplies no desired state.
* `ISRadioAction.isValidToggleOnOff/performToggleOnOff` checks for power
  and reverses the device's current state. No new power state, selected
  station or media is carried in this form.

Unsupported addresses and operations receive a [private refusal](#server-rejection).
After matching the session, player and complete typed arguments, the
server consumes the fresh reference and sends one rejection within the
refusal budget. Foreign actors, malformed tables, stale references and
overlaps with an active timed inventory or window action receive no
reaction. No action enters policy, storage or
broadcast because the world operations are unsupported. No Accept or
Done is synthesized for that fallback. **UNVERIFIED** — successful radio
commands and sheet removal.

## Window and curtain completion

The Build 42.23.0 household reference recording ties five requests
on the same ground-floor tile to timed replies and separate
[ID 197 object updates](game-197-SyncIsoObject.md#intact-window-and-attached-curtain).
All ID 122 messages use reliable ordered channel 1. Accept contains an
i64 duration in milliseconds, Done only the reference and OnlineID.

| Object and reference | Request | Accept | Done | State message |
| --- | ---: | ---: | ---: | --- |
| Window 132 | 1108 | 1109, 20 ms | 1110 | Client 1126 open |
| Window 134 | 1172 | 1173, 20 ms | 1176 | Client 1191 closed |
| Window 136 | 1205 | 1206, 20 ms | 1207 | Client 1226 open |
| Window 138 | 1379 | 1381, 20 ms | 1382 | Client 1413 closed |
| Curtain 140 | 1444 | 1445, 0 ms | 1449 | Server 1449 closed |

`ISOpenCloseWindow.getDuration` supplies one unit. Its `complete`
returns without toggling. The client's `perform` initiates opening or
closing. Done therefore releases the animation before the client sends
the resulting state. `ISOpenCloseCurtain.getDuration` supplies zero
units and its `complete` toggles the resolved object server-side.

Ruzoid honors an existing `window_controls` record for a matched
intact 50-point pane, unlocked with no permanent lock, barricade or
armed alarm. A curtain requires the matching attached object and
explicit unlocked, unbarricaded state. The saved position and
revision are authoritative. See [first opening](#first-indoor-opening)
for an intact pane without a record.

For a window the tick checks the matching ID 197 against the pending
animation and both positions before submitting the durable change.
The five-second report timeout is a local limit. A missing report
expires without a change. For a curtain the worker
must commit before Done. Both controls share the existing timed
action exclusion and reference sequence. A [committed strike](game-089-SmashWindow.md#operable-panes)
sets the closed pane to zero health and retires only its control.
The paired curtain remains available on the host. Stock-client execution
against Ruzoid and contested interactions remain **UNVERIFIED**.

### First indoor opening

The local Ruzoid session declined three `ISOpenCloseWindow` requests
on a reset with zero window control records. A later impact could still
succeed because the impact reader uses a separate pane index. These
are log observations only. The three original targets are **UNVERIFIED**.

`ISWorldObjectContextMenu.onOpenCloseWindow` and
`AdjacentFreeTileFinder.FindWindowOrDoor` prefer a standable square in
the current room. `OpenWindowState` permits a character indoors to open
a normally locked window. A permanent lock remains disqualifying.
`IsoWindow.ToggleWindow` clears the ordinary lock and toggles the pane
before the [197 report](game-197-SyncIsoObject.md#first-indoor-opening).
The constructor supplies a closed, 50-point single pane. A randomized
initial lock is separate from the sprite's permanent lock.

Ruzoid allows the first window request from a checked, unobstructed
room side of a [known operable pane](../../../tools/map-discovery.md#window-interiors).
The server has no generated barricades or active window alarms on
these sites. A saved impact or control always takes precedence.
The first request cannot be a curtain change. Only the exact open
report after Accept and Done can authorize the worker to initialize the
unlocked control and commit revision one. Without that report no new
record exists. A verified directly attached curtain starts open per
`IsoCurtain`'s sprite constructor. Extra trailing objects never grant
curtain access. The first attempt from outside, diagonal reach and
forcing a lock remain **UNVERIFIED** and disabled.

## Drinking, appliances and plowing

The extra solo run produced these five additional request forms. Each
has the [same client header and table framing](#curtain-pane-and-radio-requests)
on ordered channel 1. Offsets include the game envelope. The first
column numbers ID 122 requests in that recording.

| Extra | Client type | Bytes | Ordered keys and value tags | Player value | Target value |
| --- | --- | ---: | --- | ---: | ---: |
| 29–34 | `ISPlowAction` | 74 | character 8, gridSquare 13, item 27 | 40 | 57 |
| 36 | `ISTakeWaterAction` | 102 | character 8, item 27, waterObject 7, waterTaintedCL 5 | 45 | 71 |
| 37 | `ISToggleStoveAction` | 72 | character 8, object 7 | 47 | 60 |
| 44 | `ISToggleLightAction` | 72 | character 8, object 7 | 47 | 60 |
| 46 | `ISLightActions` | 105 | mode 1, character 8, lightswitch 7, item 27 | 67 | 85 |

The first request targets a square using i32 X and Y in tiles and
i8 floor. There is no object index. The six requests vary only in
reference and tile. The remaining targets are kind 1 NetObjects.
The light toggle and bulb operation name the same switch. Every
listed item field is null without a payload. The water request ends
with boolean false at offset 101. The switch mode is UTF
`RemoveLightBulb`. Neither request names an inventory instance.

The client constructors and `NetTimedAction.set` establish the keys.
`ISPlowAction.isValid/complete` checks for existing furrows and can
work without a tool. `ISTakeWaterAction.new/transferFluid` uses thirst
and available volume for a direct drink. The client's taint flag cannot
establish fluid safety or volume. `ISToggleStoveAction.complete` and
`ISToggleLightAction.complete` switch the existing device.
`ISLightActions.isValidRemoveLightBulb/completeRemoveLightBulb`
requires a modifiable switch with a bulb. The request proves none
of these conditions.

The same [private refusal](#server-rejection) applies after identity,
shape and replay checks. No farm, fluid, inventory or device state
changes. **UNVERIFIED** — successful exchanges, tainted water, other
switch modes, carried vessels and tools.

## Exercise and rest requests

The Build 42.23.0 solo extra-actions run includes four 304-byte
`ISFitnessAction` requests for burpees, two 245-byte requests for
sit-ups and one 80-byte `ISRestAction`. Each uses the
[common header](#timed-action-exchange) with state 1, primary slot
zero and empty name. Offsets below include the game envelope.
The [client fixtures](../../../crates/protocol/tests/fitness_rest.rs)
retain argument lengths and replace display text with filler.

The exercise argument table starts at offset 26 with i32 count 5.
Every outer key is a tag 1 UTF string. Offsets give the value tag.

| Key | Tag | Burpees | Sit-ups | Payload |
| --- | ---: | ---: | ---: | --- |
| `character` | 8 | 42 | 42 | i16 OnlineID and local index zero |
| `exercise` | 1 | 57 | 57 | UTF exercise key, `burpees` or `situp` |
| `timeToExe` | 2 | 79 | 77 | f64 10, requested minutes |
| `exeData` | 3 | 98 | 96 | Ordinary Kahlua table with five entries |
| `exeDataType` | 1 | 294 | 237 | UTF exercise key again |

`exeData` uses i32 count 5 and ordinary tag 0 string keys. The first
four values are tag 0 UTF strings for `type`, `name`, `tooltip` and
`stiffness`. The last is `xpMod` with ordinary tag 1 and f64 0.8
or 1.0 respectively. These are client data, never trusted XP rules.
`ISFitnessAction.new` converts minutes to the local stopping time.
`serverStart` selects the exercise and schedules repeated animation
events. A successful action would require authoritative repetition
and stamina accounting. The submitted minutes are not a server
acceptance duration.

The rest table starts at offset 23 with i32 count 3. At 39, `character`
has the same tag 8 value. At 49, `bed` is a tag 7 stationary object
with kind 1, i16 index 2, i32 X and Y in tiles and i8 floor. At 78,
`useAnimations` is tag 5 followed by true. `ISRestAction.serverStart`
checks furniture occupancy and sets sitting state. `getDuration`
depends on the character's endurance. Neither the object reference
nor the animation flag proves that a seat is available.

`NetTimedActionPacket.processServer` checks the action's character
against the connection player before a successful start. Ruzoid's
generic decoder checks table structure only. These requests have no
supported gameplay operation. A fresh, well-formed request from an
admitted player follows the [private refusal](#server-rejection)
path, with the session's online ID and no Accept, Done, XP award,
endurance update or furniture change. No gameplay decision occurs.
The diagnostics use the corresponding catalog label, never a value
from the argument table. **UNVERIFIED** — live handling of the refusal
by these two client actions, repetition effects and rest simulation.

## Server rejection

The [solo treatment checks](../SOLO.md) showed an unresolved pending
action on older builds when a complete request had no supported operation.
The tick uses the seven-byte private refusal below for a structurally
valid primary-slot request that failed dispatch, including unsupported
actions. The reply uses the session's assigned player. No argument can
choose a recipient. Suppress stale, active and completed references,
malformed tables and the client-driven `ISWaitWhileGettingUp` transition
(solo window frame 74 pairs its request with cancellation). The latter
forces its own completion in `ISWaitWhileGettingUp.start/update` and
continues queued work in `perform`. Leave that transition untouched.
The refusal shares a four-per-second budget with transfer failures.
It cannot authorize a gameplay mutation. Unsupported table encodings
and the behavior of every caller on refusal remain **UNVERIFIED**.

Debug diagnostics for this refusal use only an exact key from the
embedded action catalog or the fixed label `Other`. No submitted name,
argument or payload is formatted. The label is observational. A catalog
entry cannot authorize an action or change the refusal budget.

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

**UNVERIFIED** — observer delivery after replacing an occupied location, different character
modifiers, other argument tags and a garment-specific refusal on the wire.

[Fixture tests](../../../crates/protocol/tests/equipment.rs) ·
[Garment actions](../../../crates/protocol/tests/equipment_actions.rs) ·
[Hand selection](../../../crates/protocol/tests/hands.rs)

## Vehicle door actions

The local 13:00:53 Build 42.23.0 run includes three timed actions on
vehicle 254. Each client request has the [standard header](#timed-action-exchange)
with nonzero reference at offset 3, state 1, i16 local slot zero, UTF
action type and empty UTF name. All offsets include the game envelope.
An i32 table count precedes tag 1 UTF keys in the order shown. Numeric
fields are big endian.

| Action type | Bytes | Count at | `character` tag 8 | `vehicle` tag 12 | `part` tag 11 |
| --- | ---: | --- | ---: | ---: | ---: |
| `ISUnlockVehicleDoor` | 71 | 2 at 30 | 46 | absent | 57 |
| `ISOpenVehicleDoor` | 85 or 86 | 3 at 28 | 44 | 58 | 68 |
| `ISCloseVehicleDoor` | 86 or 87 | 3 at 29 | 45 | 59 | 69 |

`PZNetKahluaTableImpl` and `PlayerID.write/parse` define the values.

- Tag 8 carries an i16 OnlineID followed by a signed local player
  index. Both were zero. Only the OnlineID is normalized to 4 in
  the fixtures. The outer connection slot and this inner index both
  remain zero. A valid identifier does not authenticate the actor.
- Tag 12 carries an i16 vehicle ID. Tag 11 carries its own i16
  vehicle ID followed by a UTF part identifier. The latter is a
  script name, with no numerical part or seat index. Both vehicle
  references must agree when present. The unlock constructor obtains
  the vehicle from the part.
- The [captured Request reader](../../../crates/protocol/src/vehicles/doors.rs)
  accepts the observed combinations only. Unlock uses `TrunkDoor`.
  Open and close use `DoorRearLeft` or `DoorFrontLeft`. Vehicle IDs
  follow `VehicleIDMap` (0–32766), and OnlineIDs are in 0–1023.

| Request frame | Reference | Operation | Accept frame and duration | Final frame and state |
| ---: | ---: | --- | --- | --- |
| 3386 | 155 | Unlock trunk | 3387, 20 ms | 3390, Reject |
| 3404 | 156 | Unlock trunk | 3405, 20 ms | 3406, Reject |
| 3837 | 157 | Open rear left | 3838, 0 ms | 3839, Done |
| 3848 | 158 | Close rear left | 3852, 0 ms | 3856, Done |
| 4664 | 162 | Open front left | 4665, 0 ms | 4666, Done |
| 4677 | 163 | Close front left | 4679, 0 ms | 4680, Done |
| 4726 | 164 | Open front left | 4727, 0 ms | 4728, Done |
| 4741 | 165 | Close front left | 4742, 0 ms | 4744, Done |
| 4769 | 166 | Open front left | 4770, 0 ms | 4772, Done |
| 4785 | 167 | Close front left | 4787, 0 ms | 4788, Done |

`NetTimedActionPacket` uses reliable ordered channel 1. Its server
handler checks the player before starting an action. The 15-byte
Accept carries an i64 duration in milliseconds. The seven-byte
Done (3) and [Reject (0)](#server-rejection) omit it. Each reply
names the player's OnlineID and original reference. The client
applies that result to the matching pending action. Frame spacing
does not determine the duration. `NetTimedAction.getDuration` multiplies
adjusted time by 20. The Lua `getDuration` functions give one unit
for unlock with a resolved part and zero for open and close.

The respective Lua `complete` handlers look up the door. Unlock can
fail when the door remains locked. Open requires an unlocked door to
set the open state. Close clears that state. They can transmit a door
part update separately. The [fixture tests](../../../crates/protocol/tests/vehicle_doors.rs)
check the requests and timed replies only. Only the [registered sedan](#active-sedan-doors) can execute the supported door operations. An admitted player
gets a private [refusal](#server-rejection) for a fresh unsupported
door operation. The tick checks the connection's OnlineID against the
typed argument before consuming a reference. A mismatched vehicle,
wrong actor, invalid table or replay cannot trigger that response.
**UNVERIFIED** —
the reason for each failed unlock, successful unlocking, other door
names and the resulting vehicle part replication.

## Passenger door names

`PZNetKahluaTableImpl` tag 11 transmits the vehicle ID and the part's
own string ID regardless of the passenger side. `BaseVehicle.getPassengerDoor`
resolves the door named by the script passenger. The [full CarNormal](game-069-VehicleFullUpdate.md)
has the following installed parts. The separate `PassengerRequest`
reader accepts the three-argument open and close actions for these
names only. Seat and part numbers below are local model lookups.

| UTF part name | Seat | Part index | Evidence for ID 122 |
| --- | ---: | ---: | --- |
| `DoorFrontLeft` | 0 | 19 | Captured open and close |
| `DoorFrontRight` | 1 | 20 | Client writer and script |
| `DoorRearLeft` | 2 | 21 | Captured open and close |
| `DoorRearRight` | 3 | 22 | Client writer and script |

**UNVERIFIED** — a right-side request from a real client. Tests substitute
these source-derived names in the validated argument shape and do not
count the substitutions as captures.

## Hood and trunk requests

The Build 42.23.0 client sent these primary-slot requests during the
16:08:51 Ruzoid drive. Each uses the three-argument open layout
[above](#vehicle-door-actions), with OnlineID 0 and both vehicle
references equal to 1. The tag 11 part name begins at byte 73.

| Frame | Reference | Length | Part | Fixture |
| ---: | ---: | ---: | --- | --- |
| 182 | 11 | 83 | `EngineDoor` | [Open hood](../../../crates/protocol/tests/fixtures/vehicles/door-open-hood.bin) |
| 221 | 13 | 82 | `TrunkDoor` | [Open trunk](../../../crates/protocol/tests/fixtures/vehicles/door-open-trunk.bin) |

These are panel requests, distinct from the captured two-argument
unlock action. The reader also accepts the existing three-argument
close action with the same part names. The client uses the same
tag 11 part writer for both operations. The game owner must validate
the actor, vehicle, reach and timed reference before issuing a
zero-duration Accept and Done or the standard Reject. A changed panel
uses [ID 70](game-070-VehicleUpdate.md#hood-and-trunk) independently
of the private timed reply. **UNVERIFIED** — a close request for either
panel and the panel-specific replies on the wire. Neither recorded
open request received a timed reply in this session.

## Active sedan doors

For introduced CarNormal passenger doors, the server resolves
the requested part from the model and checks the active player against
the corresponding seat or outside position. The supported car has four
unlocked doors. The zero-duration operations observed above receive
Accept and Done on channel one, with a separate [door update](game-070-VehicleUpdate.md)
when the state changes. A stale reference cannot repeat the operation.
Only valid generations with no simultaneous timed action can operate a
door. The trunk unlock operation remains outside this passenger handler.
**UNVERIFIED** — operation on a stock Ruzoid client.

## Driver engine requests

The Build 42.23.0 drive recorded these menu actions for the driver
of vehicle 222. Both directions use reliable ordered channel 1.

| Request frame | Reference | Action | Size | Accept, duration | Done | Separate [engine state](game-070-VehicleUpdate.md#engine-transitions) |
| ---: | ---: | --- | ---: | --- | ---: | --- |
| 293 | 199 | [ISShutOffVehicleEngine](../../../crates/protocol/tests/fixtures/vehicles/engine-off.bin) | 53 | 294, 0 ms | 296 | ShuttingDown 299, Idle 345 |
| 380 | 200 | [ISStartVehicleEngine](../../../crates/protocol/tests/fixtures/vehicles/engine-start.bin) | 51 | 381, 0 ms | 382 | Starting 384, StartingSuccess 388, Running 418 |

After the envelope the client sends the u8 nonzero reference, u8
request state 1, i16 local slot 0, UTF action type, empty UTF action
name and i32 table count 1. Its only entry is u8 tag 1, UTF
`character`, u8 tag 8, i16 OnlineID and local index byte 0.
There is no vehicle ID, authority flag, item or key assertion.
The [typed reader](../../../crates/protocol/src/vehicles/ignition.rs)
requires the primary slot in both places. The recipient must match
the OnlineID to the active session and resolve the current driver seat.
The 15-byte Accept and seven-byte Done replies use the
[timed result layout](#vehicle-door-actions). Done completes the
driver's request. The engine can still be in transition.

`ISVehicleMenu.onStartEngine` and `onShutOff` queue the respective
actions. In the shared `ISStartVehicleEngine` and
`ISShutOffVehicleEngine` scripts, `getDuration` returns zero and
`isValid` and `complete` check the driver's current vehicle. Manual
shutdown requires no key. Start checks the driver's inventory for
the vehicle's key ID. `BaseVehicle.tryStartEngine` also recognizes a
key already in the ignition, a hotwired vehicle or VehicleEasyUse.
Frame 331 includes a key in the ignition and no hotwire in the
[properties update](game-070-VehicleUpdate.md#driving-session).
Starting a keyless vehicle is **UNVERIFIED** in this capture.

The action reader grants no access. Keyboard acceleration while idle
can instead trigger `CarController`'s `vehicle/startEngine`
[client command](game-198-ClientCommand.md). It is outside this reader.

Ruzoid accepts the two timed operations only from the actual driver
of the published, hotwired CarNormal. The car starts with a charged
battery, working engine and full tank. An attempt requires enough
charge for the successful path even after the 0.025 starter cost.
A start or shutdown outside Idle or Running respectively is refused.
An accepted start enters Starting and consumes charge exactly once.
[Engine updates](game-070-VehicleUpdate.md#engine-transitions) use
the successful transition sequence. Charge and pose are checkpointed.
Automatic recharging, failures, retries, depletion of engine fuel
and the keyless sequence on a real Ruzoid client are **UNVERIFIED**.

## Panel approach

An on-foot request to operate a hood, trunk lid or rear lock requires a
clear approach to the center of the appropriate script area. The checked
Build 42.23.0 CarNormal areas are Engine and TruckBed. Their centers
lie on the longitudinal axis, 1.5385 model units ahead of or behind the
car's center. `VehicleScript.Loaded` scales both by 1.82. The tick checks
current world edges before a decision and uses the existing timed rejection
when the route is blocked. Interior lock controls do not require a second
approach. **UNVERIFIED** — exact client obstruction behavior for wall
positions inside the interaction area.

For a passenger door an on-foot player must be within two tiles of the
named [outside point](game-081-VehicleEnter.md#exterior-approach) and
have an unobstructed route to it. The occupant operates the corresponding
door from inside. These are server admission checks. The character's
route during actual entry is checked again for ID 81.

## Body panel handling

During the Ruzoid drive the stock client requested EngineDoor at
16:09:35 and 16:09:39 and TrunkDoor at 16:09:43. No response was
queued for those previously unrecognized references. ID 121 cancelled
the first two. Both `ISOpenVehicleDoor` and `ISCloseVehicleDoor`
report zero duration. The shared scripts change the part door and
request door replication. Ruzoid validates the character, both vehicle
references, current generation, action number and idle action queue.
Only a stopped CarNormal with an on-foot actor at the corresponding
end can accept these requests.

The CarNormal script names the front and rear interaction areas
`Engine` and `TruckBed`. Their centers along the longitudinal axis are
±1.5385 times model scale 1.82. Full width and length are respectively
0.8901 and 0.4725 times that scale. The tick allows an extra half
tile at the edges for movement sampling while requiring the actor
to remain at the correct end and outside the car's center.
A valid request yields private Accept and Done and a nearby ID 70.
Reentry publishes current open states through 69. An invalid target or
veto yields private Reject when a verified reference can be recovered.
The trunk's item inventory and repair actions remain separate.

## Trunk lock requests

The 16:16:02 Ruzoid session captured both previously unverified panel
closures and a request to lock the trunk. All three are client ID 122
requests for slot 0, OnlineID 0 and vehicle 1. Offsets include the game
envelope. The [door arguments](#vehicle-door-actions) apply unchanged.

| Frame | Reference | Length | Action | Part |
| ---: | ---: | ---: | --- | --- |
| 3419 | 62 | 84 | [Close hood](../../../crates/protocol/tests/fixtures/vehicles/door-close-hood.bin) | `EngineDoor` |
| 3454 | 64 | 83 | [Close trunk](../../../crates/protocol/tests/fixtures/vehicles/door-close-trunk.bin) | `TrunkDoor` |
| 3508 | 69 | 69 | [Lock trunk](../../../crates/protocol/tests/fixtures/vehicles/door-lock.bin) | `TrunkDoor` |

Both close requests carry separate vehicle and part arguments. The
`ISLockVehicleDoor` constructor takes only the character and part.
Byte 3 is the action reference. The action name begins at 9 and the
empty UTF field at 26. The i32 argument count at 28 is 2. The character
tag 8 at 44 precedes the i16 OnlineID and local slot. The part tag 11
at 55 precedes the i16 vehicle ID and UTF part name at 58. The existing
[unlock](../../../crates/protocol/tests/fixtures/vehicles/door-unlock.bin)
has the same arguments two bytes later because of its longer action name.
The typed lock reader accepts only these two actions on `TrunkDoor`.

In Build 42.23.0 the two shared vehicle timed actions have different
completion checks. `ISLockVehicleDoor.getDuration` gives zero. The
action requires an unlocked door, sets an intact lock and requests a
door update. `ISUnlockVehicleDoor.getDuration` gives one unit or 20 ms
for a resolved part. Completion calls `BaseVehicle.toggleLockedDoor`,
requests an update and fails if the door remains locked.
`BaseVehicle.canUnlockDoor` requires a locked, unbroken part and a
seated actor, a matching key or an accessible child window. That
window must be open, destroyed or missing its installed item. Having
no child window does not grant access. A hotwire is independent of
the key check. `ISVehicleMenu` queues the requested operation based
on the trunk lock, while the loot window's `VehicleLockTrunk` queues
a close before locking.

The owner resolves identity, vehicle, reach, part state and reference
before acknowledging the action. A private terminal result clears the
pending reference. Published door state uses [70](game-070-VehicleUpdate.md#trunk-lock)
and [69](game-069-VehicleFullUpdate.md#trunk-lock) on later introduction.
Frame 3508 stalled without a receipt. **UNVERIFIED** — live successful
lock and unlock replies and lock requests targeting other doors.

### Commercial glass and wall-mounted objects

The Build 42.23.0 road session at 16:16:02 sent three complete slot-zero
requests. The observed references and ground-floor targets are:

| Sample | Action | Reference | X | Y | Object index |
| --- | --- | ---: | ---: | ---: | ---: |
| 4501 | ISSmashWindow | 73 | 11687 | 8375 | 1 |
| 4517 | ISOpenCloseWindow | 74 | 11687 | 8375 | 1 |
| 4565 | ISSmashWindow | 76 | 11685 | 8389 | 3 |

The first two requests address permanently closed shop glass. A client
may request opening it. `IsoWindow` initializes its permanent lock from
`WindowLocked`, and the sprite lacks an open offset. The server rejects
that opening and never accepts a class 26 replacement for the shopfront.
The third request addresses a separate window after a wall-mounted air
conditioner. The wall trim attaches to its frame. The conditioner
occupies object two, the ordinary pane three, and the directly attached
curtain four. See `CellLoader`'s object creation and overlay handling,
`IsoWindow`'s sprite constructor and the [supplemental map checks](../../../tools/map-discovery.md#facade-panes).

The existing [timed impact](game-089-SmashWindow.md#facade-panes)
requires the same active owner, exposed hands, valid treatment state,
exact approach and unchanged pane. Only a separate operable pane can
enter the indoor opening path. Successful live replay at these two
addresses is **UNVERIFIED**. The C122 evidence shows intent only.

## CarNormal door presentation

In the 42.23.0 client `ISOpenVehicleDoor.start` asks for a local
part animation, sound and actor or passenger animation. The stock
`CarNormal` template references `Door`, `EngineDoor` and `TrunkDoor`.
The latter two have open/close sounds and actor actions. The door
template also supplies actor actions. No separate moving hinge
clip or per-panel model was identified on this car.
`BaseVehicle.playPartAnim` requires an actual clip and part model.
Its update checks the Opened/Closed tracks when available.
The [part update](game-070-VehicleUpdate.md) carries the physical
open bit. It cannot provide a missing client model. A different
static mesh or an extra animation packet for this specific sedan
remains **UNVERIFIED**.

## Multilevel windows

The `NetObject` in the existing building window, curtain and strike
requests carries signed i8 Z in floors after the two i32 tile coordinates.
The checked world range is −32 through 31. `CellLoader` builds square
objects from the layers on that floor. A floorless exterior wall can
have a different window ordinal from a wall over a solid floor. The
[additional index](../../../tools/map-discovery.md#multilevel-windows)
binds the actor and object to the same floor. Perpendicular walls
count separately from frames. A standalone permanently locked pane
admits a strike only. An actor standing in a
different story of the same building is out of range.

The same admission, reservation and commit rules as for the original
ground addresses apply. Initial openings still require a clear room
side. Obstructed, ambiguous or dynamic addresses cannot be enabled
by client claims. The timed owner must still have its verified
position before the [report](game-197-SyncIsoObject.md#multilevel-windows)
is accepted. **UNVERIFIED** are live Ruzoid upper-level and basement
interactions and placements generated outside the static cell packs.

`luautils.walkAdjWindowOrDoor` uses `AdjacentFreeTileFinder.FindWindowOrDoor`.
It prefers the same room and uses `IsoGridSquare.canStand` for direct
positions on either side. An opaque solid blocks the actor. A transparent
solid immediately adjacent to the edge can support the actor without
supporting [loose glass](game-137-AddBrokenGlass.md#multilevel-windows).
The index distinguishes active panes, destroyed placements, protected
edges and unsupported surfaces. A signed layer with no verified direct
approach cannot authorize a request. Fallback diagonal pathfinding is
**UNVERIFIED** and remains unavailable.

An admitted movable storage site directly across the window does not
change its ordinal. None of the fifteen supported variants blocks a
stance on that edge. The opening and a reverse strike therefore do not
depend on the current placement. A forward strike additionally reserves
the [variable landing](game-137-AddBrokenGlass.md#movable-furniture).
Placing storage on committed glass, or changing the landing while such
an impact is pending, uses the existing private timed refusal.
