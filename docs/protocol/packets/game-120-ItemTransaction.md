# ItemTransaction

[Packet index](README.md#two-player-observations) · Game ID 120 · `86 00 78` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 1 | 30 | 1 | RO-1 | 2330 | 2330 |
| M | Server | 2 | 38 | 1 | RO-1 | 2333 | 2339 |
| N | Client | 9 | 33 | 1 | RO-1 | 7767 | 31287 |
| N | Server | 18 | 41 | 1 | RO-1 | 7771 | 31303 |
| T | Client | 18 | 26–34 | 4 | RO-1 | 633 | 7807 |
| T | Server | 36 | 28–42 | 5 | RO-1 | 636 | 7813 |
| U | Client | 2 | 33 | 1 | RO-1 | 1991 | 2047 |
| U | Server | 4 | 41 | 1 | RO-1 | 1993 | 2055 |

Reference: `PacketTypes.PacketType.ItemTransaction` and `ItemTransactionPacket`. Observed sizes are samples, not protocol limits.

## Single-item transfer

After the envelope, `ItemTransactionPacket` uses a one-byte transaction
ID, a one-byte state, a [ConnectionPlayer](game-016-HumanVisual.md) i16,
an i32 entry count of one and the i32 item instance ID or the pickup
sentinel described below. The source and destination follow.
Numeric fields use big endian.

`Transaction.set` advances the reference modulo 256 while skipping zero.
The counter is independent of [timed actions](game-122-NetTimedAction.md).
T607 and T633 both have reference 1. T678 and T731 both have reference 2.
Ruzoid tracks the last completed reference in each domain per generation.
The next 1 to 127 steps in the 255-value ring are accepted as forward
progress. This local replay limit allows skipped requests. Larger gaps
and reuse following an entire wrap are **UNVERIFIED**. Reliable ordered
delivery handles retransmission separately.

| ContainerID kind | Fields after the type byte |
| --- | --- |
| 0, undefined | No fields. Source of a completed pickup. |
| 1, dead body | i32 X and Y, i8 Z, i16 index. Observed in [contents requests](game-134-RequestItemsForContainer.md) and [additions](game-125-AddInventoryItemToContainer.md). |
| 2, world object | i32 X and Y, i8 Z, i32 world item instance ID |
| 4, object container | i32 X and Y, i8 Z, i16 object and container indices |
| 6, vehicle | i32 X and Y, i8 Z, i16 vehicle ID and i16 part index |
| 7, player inventory | i16 ConnectionPlayer |
| 8, carried container | i16 ConnectionPlayer, i32 containing item instance ID |
| 9, floor | i32 X and Y, i8 Z, u8 additional square count zero |

The client request has state 1 and a zero option byte. Server accept and
done states 2 and 3 use option 4 and append an i64 duration. N7767,
N7771 and N7795 move an item from inventory to an object. N7850, N7855
and N7890 reverse the direction. Each exchange uses 33, 41 and 41 bytes.
M2330, M2333 and M2339 use a floor destination, taking 30, 38 and 38 bytes.
The inventory player must match the actor. A transfer requires separate
world validation and ownership checks.

## Two rags in one transaction

The stock 42.23.0 client on Ruzoid transferred a loose rag to a cupboard
and back in solo transfer frames 42 and 72 (33 bytes each). Selecting
both rags produced the [54-byte client request](../../../crates/protocol/tests/fixtures/equipment/station-pair.bin)
in frame 116 on RO-1. The previous build refused it. Frame 118 is the
five-byte state 0 cancellation. The two entries have distinct positive
IDs. They name the same source and destination, in the same order.

After restarting Ruzoid, the same character used **Put in Container**
on Rag (2) and **Grab All** in the cupboard. Solo pair frames 31 and
[75](../../../crates/protocol/tests/fixtures/equipment/station-pair-back.bin)
each contain one 54-byte request on RO-1. The second uses a new
reference and reverses the endpoints for the same two IDs in order.
The sanitized frame 31 matches the frame 116 fixture byte for byte.
The inventory weight changed from 1.19 to 0.99 and back to 1.19.
The cupboard went from 0.9 to 1.1 and back to 0.9. Each accepted
selection generated one MovePair action. Only the stock client's
requests contribute capture evidence.

| Offset | Client request field |
| ---: | --- |
| 3 | u8 transaction reference, shared by both items |
| 4 | u8 state 1 |
| 5 | i16 primary player slot zero |
| 7 | i32 count 2 |
| 11, 32 | i32 instance ID |
| 15, 36 | Deposit source, kind 7 including the i16 inventory owner. Withdrawal source, kind 4 including square, object and compartment. |
| 18, 39 | Deposit destination, kind 4 including square, object and compartment |
| 29, 50 | Withdrawal destination, kind 7 including the i16 inventory owner |
| 53 | u8 options zero for the whole transaction |

`ItemTransactionPacket.parse/write/processServer`, `Transaction.update/updateItem`
and `TransactionManager.update/setStateFromPacket` establish the reply
sequence. In the reverse request kind 4 precedes kind 7 in both entries.
One 62-byte Accept covers both entries in order, with the OnlineID in all
three player fields, state 2 and option 4 followed by one i64 duration
in milliseconds. After commit, [remove](game-126-RemoveInventoryItemFromContainer.md#paired-transfers)
then [add](game-125-AddInventoryItemToContainer.md#paired-transfers)
for each entry in order. A single 62-byte Done (state 3) repeats the
accepted list and duration. The client matches the reference and updates
the first entry's container overlays. A rejected request uses only the
reference and state 0. No success is sent for a partial change.

Ruzoid admits exactly two unequipped instances of the same
[pristine simple type](../../INVENTORY.md#catalog-supplies) between one
previously disclosed compartment and the authenticated root. The packet
does not carry the item's type or weight. Both IDs must resolve to one
server catalog key and registry index, with matching canonical records
outside their identity fields. Bag, carton and clothing pairs are excluded.
Inventory ownership, reach, distinct IDs, capacity and the complete ordered slot
snapshot are checked as one operation. `Transaction.getDuration` uses the
maximum across entries. Two 0.1 weight rags at 50 units and 20 ms per
unit give 100 ms before modifiers. For these two endpoints the normal
duration in milliseconds equals the common weight in thousandths capped
at 3000. Ruzoid enforces a minimum of 10 ms. The solo run verifies that the stock
client completed both directions with these replies. **UNVERIFIED** —
independent reference reply bytes, live transfers of other simple types,
trait modifiers and larger lists.

## Inventory to floor

The complete M exchange uses reliable ordered channel 1. The server
uses the actor's OnlineID for both the actor and the inventory owner.

| Frame | Milliseconds since request | Message |
| --- | ---: | --- |
| M2330 | 0 | Client transfer from primary inventory to one floor square |
| M2333 | 24 | Server accepts with duration 10 |
| M2337 | 66 | [Remove the instance from inventory](game-126-RemoveInventoryItemFromContainer.md) |
| M2339 | 104 | [AddItemToMap](game-129-AddItemToMap.md), then Done with duration 10 |

This exchange uses a world object for the destination. ID 125 does
not appear. `Transaction` also handles detaching an equipped instance.
The world owner must check ownership, access to the square and placement
before committing the move. The duration is in milliseconds and can
depend on item weight, container type and player modifiers. Ten is the
observed value for this particular transfer.

## Floor to inventory

T633–640 repeats the M drop sequence with a 20 ms duration. The
world object at T640 has index 1. This same primary survivor retrieves
the instance in the following ordered channel 1 exchange.

| Frame | Sender | ID | Bytes | Effect |
| --- | --- | ---: | ---: | --- |
| T678 | Client | 120 | 33 | Request a single world item for the primary inventory |
| T679 | Server | 120 | 41 | Accept, duration 1000 ms |
| T699 | Server | [132](game-132-RemoveItemFromSquare.md) | 14 | Remove index 1 on the same square |
| T699 | Server | [125](game-125-AddInventoryItemToContainer.md) | 116 | Give the actor one item with the original instance ID |
| T699 | Server | 120 | 28 | Complete the action, duration 1000 ms |

The i32 after the count is **−1** in all three transaction messages.
It selects the world object itself. In Request and Accept, source
kind 2 carries the actual inventory instance ID on the square.
The client uses local slot zero in both actor and destination fields.
The server replies with the actor's OnlineID in both positions.
The destination is kind 7 throughout. Done clears the source to kind
0, omitting 13 bytes. Its association comes from the action reference.
The option byte and duration follow the rules above.

`TransactionManager.getItemId`, `Transaction.set` and `ContainerID.findObject`
distinguish the loose item from a transfer out of a bag on the floor.
`Transaction.updateItem` resolves the object again, removes it from the
map, transfers the instance and clears the source. `TransactionManager.update`
sends Done to the actor. On the client, the inventory and map notifications
apply the changes. Transaction status alone cannot perform the transfer.

[Pickup fixture tests](../../../crates/protocol/tests/pickup.rs)

## Bags on the ground

The Build 42.23.0 source distinguishes a child of a dropped bag from
the whole-bag pickup above. `InventoryItem.getOutermostContainer` stops
at the floor. `ContainerID.set` and `findObject` therefore identify
the bag by kind 2, its square (i32 X, i32 Y, i8 Z) and its i32 item ID.
The ID of the internal container never replaces the bag's item ID.
`TransactionManager.getItemId` returns the **child** ID for a transfer
from inside the bag. The −1 sentinel still selects the entire world item.

The supported request is one direct transfer between kind 7 (primary
inventory) and kind 2. Both directions use the 33-byte request described
above, with the child ID in the entry and no option bits. Ruzoid requires
positive, distinct bag and child IDs as in its saved inventory. The two
endpoints occur in source then destination order. `ItemTransactionPacket`
accepts by writing both endpoints in the same order with the actor's
OnlineID replacing each local reference. Accept is 41 bytes.

After a successful move, `Transaction.updateItem` clears a kind-2 source
for a non-floor destination, even when the bag stays on the ground.
`TransactionManager.update` writes Done using this changed state.

| Route | Ordered changes before Done | Done endpoints | Done bytes |
| --- | --- | --- | ---: |
| Store | Private 126, [ground 125](game-125-AddInventoryItemToContainer.md#bags-on-the-ground) | 7 → 2 | 41 |
| Retrieve | [Ground 126](game-126-RemoveInventoryItemFromContainer.md#bags-on-the-ground), private 125 | 0 → 7 | 28 |

Both server states retain the child ID, flag 4 and i64 duration in
milliseconds. Only the actor receives the transaction states. Changing
the contents leaves the world object in place, without 129 or 132.

**UNVERIFIED** on the wire. The [layout tests](../../../crates/protocol/tests/ground_bag.rs)
use source-derived cases and do not count as additional fixture coverage.
The client's behavior for nested ground bags and multi-item requests
remains outside this subset.

## Object containers

N7767–7795 and N7850–7890 concern the same object and container indices.
For the actor, 126 identifies the source and 125 carries the destination
item between Accept and Done. A nearby player can also get the world
container change. N7794 and N7795 both include the same object addition.
N7889 and N7890 both remove a different instance from that container.
T1135–1145 confirms the actor's sequence in isolation for an object
to inventory transfer. The object and its capacity, access and contents
must be known before allowing writes.

Ruzoid accepts single-item routes only after [disclosure](game-134-RequestItemsForContainer.md)
of the exact object slot. The actor receives Accepted, removal, addition
and Done on ordered channel 1. Only the stationary endpoint update is
shared with prior authorized viewers. Both changes use the same inventory
transaction. The 1000 ms default is local policy. Client interaction with
these registrations and the original duration remain **UNVERIFIED**.

The [fixture checks](../../../crates/protocol/tests/container_request.rs)
compare the kind-4 endpoint in both requests with the public N7794
[addition](game-125-AddInventoryItemToContainer.md#stationary-object-contents)
and N7889 [removal](game-126-RemoveInventoryItemFromContainer.md).
The private N7795 removal uses the OnlineID in the deposit confirmations.
The [sanitization](../../../crates/protocol/tests/fixtures/README.md#equipment-and-actions)
reuses replacement item and transaction IDs across the two operations.
The two deposit replies both contain 100 ms **after sanitization**.
The saved data does not include N7855 or N7890. The private addition
fixture N9649 belongs to a different exchange. The actual durations and
the retrieval reply bytes remain **UNVERIFIED**. The reference
`Transaction.setTimeData` derives a duration from the current action
via `getDuration`, including item weight and container-dependent factors.

T7747–7754, T7807–7813, U1991–1997 and U2047–2055 transfer from
a vehicle part to the actor's root inventory. The source kind is 6.
`ContainerID.findObject` resolves a vehicle and its part instead of
an object index on the square. All four requests are 33 bytes. Each
has a 41-byte Accept, a 23-byte [126](game-126-RemoveInventoryItemFromContainer.md),
an inventory [125](game-125-AddInventoryItemToContainer.md) and a 41-byte
Done. This form is documented only. Vehicle state and access remain
**UNVERIFIED** in Ruzoid.

## Carried containers

The official check T includes three transfers involving the same bag.
The inventory and bag endpoints both identify local slot zero in requests.
In replies the actor and each player endpoint use the same OnlineID.
Kind 8 carries the bag's **item instance ID**, distinct from the embedded
container ID in its [saved contents](game-125-AddInventoryItemToContainer.md#carried-bag).
The outer entry ID is the child being moved. Request flags are zero and
both server messages carry option 4 and the same i64 duration. Source
and destination are unchanged on completion.

| Request, Accept, Done | Direction | Transaction bytes | Duration | Ordered updates before Done |
| --- | --- | --- | --- | --- |
| T3759, T3760, T3768 | Inventory → bag | 26, 34, 34 | 288 ms | 126 inventory removal, 125 bag addition |
| T3839, T3840, T3855 | Bag → inventory | 26, 34, 34 | 720 ms | 126 bag removal, 125 inventory addition |
| T3883, T3885, T3903 | Bag → floor | 34, 42, 42 | 1200 ms | 126 bag removal, 129 floor insertion |

T3944–3968 retrieves that floor item into the primary inventory using the
same pickup layout as T678–699. T3990–3994 drops another item with a 5 ms
duration. These values are observations, independent of server policy.

`ContainerID.findObject` resolves a carried container in the named
player's inventory. `ItemContainer.getItemWithIDRecursive` tracks
visited containers and descends while depth is below 16. The reference
checks ancestors for cycles, destination capacity and pending moves
before acceptance. The [bag codec](../../../crates/protocol/tests/bag_transfer.rs)
only checks message structure and identity consistency. A world owner
must still verify the complete path, type definitions, ownership and
capacity and reserve all affected items.

**UNVERIFIED** — rejection, multiple entries, transfers between bags,
movement into deeper nested bags, other container pairs, directions,
offsets and extra strings.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)

### Ownership of the carried container

For the [server-owned schoolbag](game-125-AddInventoryItemToContainer.md#owned-schoolbags),
the actor must own the complete path to the addressed instance. The source must
be the direct parent of the moving item. For an equipped root item, `Transaction.updateItem` removes the matching
hand and worn references before removing the source item and adding the
destination. `ISInventoryTransferAction.update` waits for Done or Reject.
A drag into a bag can arrive without a prior timed unequip. Ruzoid stages
the release and move in one snapshot and sends appearance and hand updates
before the private removal and addition. The destination itself may stay
equipped. The release is rolled back with the move on any failure. Moving an ancestor into itself or any descendant fails. Limits apply
to every ancestor before the modified path replaces the original. A bag can
contain a second bag, but no third bag may appear on the same path. This is a
local safety policy. Nested transfers on a stock client remain **UNVERIFIED**.

### Clothing rack deposits

The Build 42.23.0 `ItemContainer.isInvalidClothingRackItem` check applies
to the physical `clothingrack` container. It accepts a `Clothing` object or
an item with the `FITS_CLOTHING_RACK` tag. The checked catalog registers
`base:fitsclothingrack` with no item assignments. The supported wearable
schoolbag is a container. Its back slot does not make it clothing.

The server checks a deposit against the destination's exact persistent
map slot before the transfer decision and again on the SQLite worker.
It uses the original item type even for floor, bag, pair and slot-to-slot
transfers. An ineligible item follows the existing rejected transaction
path. It creates no slot update or partial transfer. Withdrawals of old
contents remain possible. A clothing shop can have ordinary counters,
so room names and loot profiles cannot authorize this restriction.
The request layout is unchanged. **UNVERIFIED** — live rejection at a
clothing rack and any tag overrides outside the supported catalog.

### Direct transfers involving stationary storage

Ruzoid checks [interaction range](game-134-RequestItemsForContainer.md#interaction-range)
at each world endpoint, including a floor or second stationary destination.
A prior disclosure cannot bypass a wall after movement. This changes no
fields of the transaction.

The stock client sent **W617** and **W643** to move the same direct child
between adjacent stationary slots. Both 44-byte requests have one entry,
an item instance ID, two kind-4 addresses and zero flags. The references
are 2 and 3. This was a retry after rejection. **W1061**, **W1147** and
**W1177** each request a direct drop of another item with a kind-9
single-square target and 41 bytes. The two endpoints
must be distinct. Ruzoid requires an authorized disclosure of every named
stationary slot for the current session.

`ItemTransactionPacket.write`, `ContainerID.write` and
`Transaction.updateItem` retain both endpoints in Accept and Done.
The server replaces the local actor with the OnlineID and adds eight
duration bytes. Between phases it sends the slot removal (126) first,
then the addition (125) or floor placement (129). Other players receive
changes only for endpoints they can see. **UNVERIFIED** — successful
server replies for both routes.

The Build 42.23.0 client produced the following requests against Ruzoid.
V236 used the bag's **item** ID and a separate child ID. V386, V404 and
V418 used entry −1 and identified a loose item by its world endpoint.
All requests contain one entry, primary slot zero and no option bits.
V404 repeated V386 with a new transaction reference. V418 changed the
destination. The first server build rejected each request.

| Route | Request bytes | Accept bytes | Changes before Done | Done bytes |
| --- | ---: | ---: | --- | ---: |
| Carried bag → stationary (8 → 4) | 37 | 45 | Private 126, stationary 125 | 45 |
| Stationary → carried bag (4 → 8) | 37 | 45 | Stationary 126, private 125 | 45 |
| Loose item → stationary (2 → 4) | 44 | 52 | Square 132, stationary 125 | 39 |

According to `ItemTransactionPacket.write`, `ContainerID.write` and
`Transaction.updateItem`, each bag endpoint in a reply uses the actor's
OnlineID. A consumed world object becomes kind 0 only for Done and the
entry remains −1. The source and destination must both be reachable when
accepting the move and when committing it. A bag move requires direct
membership in the authoritative tree. A loose item must already be visible
to the actor and still occupy its reserved square. Server policy never
infers authorization from a rejected contents request.

**UNVERIFIED** on the wire — the reverse bag request, successful replies
and their durations. The [capture tests](../../../crates/protocol/tests/station_transfer.rs)
count only the two sanitized client requests.

The inventory layer can stage a direct transfer between distinct bags or add a
server-owned item to a bag after an authorized pickup. These operations apply
the same bounds to the final tree. They do not establish which wire variants
a stock client uses for those routes.

### Direct deposits and rejection

Ruzoid consumes the authenticated session's transfer reference on a
policy veto or acceptance. A later client cancellation, loss of reach or
failed commit cannot reopen that reference. Replaying a vetoed request cannot run
the decision again or generate another refusal for that reference while
it is current. The timed-action counter is independent.

Build 42.23.0 `ItemTransactionPacket.parse/write` frames the two endpoints
independently. `ContainerID.write/findObject` and `Transaction.updateItem`
also allow a carried destination with another carried source or a loose
world item. For one entry with zero request flags, use the child ID and
two distinct kind-8 endpoints for a bag-to-bag move. For a loose pickup
use entry -1 and the kind-2 world object as in a root pickup, followed
by kind 8. Accept retains both endpoints. On success a bag source remains
in Done and a removed world object becomes kind 0. The destination remains
kind 8. Send 126 or 132 for the source before the private 125 and Done.
The session slot in both endpoints must be zero on input. Server endpoints
use the authenticated OnlineID.

`Transaction.TransactionState` assigns ordinal 0 to Reject. The entire
message in either direction is `86 00 78`, one nonzero transaction reference
and byte 0. It has no player, entries or options. On receipt the client uses
`TransactionManager.setStateFromPacket` to end the matching transaction.
The server may cancel only an unsubmitted transfer for that session and
reference. An accepted but failed transfer must never send Done. Ruzoid
uses rejection for a known failure and reloads if the commit status is
unknown. Unsupported action requests with a recognizable primary-slot
request header can also receive this refusal, without an acceptance or
change to ownership. Duplicate requests for an active reference must never
reject that action. The refusal and direct bag-to-bag combination remain
**UNVERIFIED** on the wire. The direct floor deposit was exercised in the
[stock client check](../VERSION.md#inventory-checks-on-2026-12-22-and-2026-12-23).

## CarNormal cargo

The 16:26:48 Build 42.23.0 client submitted three single-item deposits
to Ruzoid. Each complete request is 33 bytes on ordered channel 1.
All three identify the same item, primary slot and vehicle. Each
original server reply was a five-byte Reject. A matching five-byte
client cancellation followed. None requested generation of contents
via ID 134. The vehicle has explored containers in its [full save](game-069-VehicleFullUpdate.md#cargo).

| Request | Reference | Container part | Server Reject | Client cancel |
| ---: | ---: | --- | ---: | ---: |
| 82 | 5 | [5, SeatRearRight](../../../crates/protocol/tests/fixtures/vehicles/cargo-seat.bin) | 83 | 84 |
| 96 | 6 | [6, GloveBox](../../../crates/protocol/tests/fixtures/vehicles/cargo-glove.bin) | 98 | 100 |
| 146 | 7 | [1, TruckBed](../../../crates/protocol/tests/fixtures/vehicles/cargo-trunk.bin) | 147 | 148 |

Offsets include the envelope. Each deposit uses reference at 3,
state 1 at 4, local i16 player 0 at 5, i32 count 1 at 7 and i32 item
ID at 11. Source 7 at 15 has i16 slot 0. Destination 6 at 18 has i32
vehicle-square X and Y at 19 and 23, signed floor byte at 27,
i16 vehicle ID at 28 and i16 part at 30. Option byte 32 is zero.
Retrieval exchanges the endpoints, with kind 6 at 15 and 7 at 29.
See [T7747 and U1991](#object-containers) for the reverse exchange.
Neither request carries a dictionary key, item data or weight.

`ContainerID.set/write` uses the square of the vehicle itself.
`findObject` needs a loaded square, then resolves the vehicle and its
indexed part's item container. The same indices in `Base.CarNormal`
identify TruckBed (1), the four seats in passenger order (2–5) and
GloveBox (6). TrunkDoor at 0 has no container. Nested kind 5, multiple
entries, other cars and direct bag routes are outside this codec.

`ItemTransactionPacket.processServer` checks the transaction before a
private Accept or Reject. The normal Accept and Done are each 41 bytes.
State 2 or 3 replaces state 1, the assigned OnlineID replaces both slot
numbers and option 4 precedes an i64 duration in milliseconds. Both
endpoints persist. `Transaction.updateItem` checks distance to the car
(up to five horizontal tiles) and source ownership before moving the
instance. It sends [126](game-126-RemoveInventoryItemFromContainer.md#vehicle-cargo)
then [125](game-125-AddInventoryItemToContainer.md#vehicle-cargo)
before completion. Vehicle changes go to relevant viewers and inventory
changes to the owner. A refusal uses [state zero](#direct-deposits-and-rejection)
without the endpoints. Cancellation and refusal never grant the item.

For ordinary inventory to vehicle moves in either direction,
`Transaction.getDuration` uses 50 times actual weight capped at three,
then applies player modifiers and converts units to milliseconds with
a factor of 20. `ItemContainer.getContentsWeight` instead sums unequipped
weights. Item identity, these weights, part access and capacity must
come from the owner of the world. The codec grants no access.
**UNVERIFIED** — a successful Ruzoid transfer and captured deposit
replies beyond refusal. The reverse exchange above has no retained
vehicle-specific fixture.

### Vehicle access and settlement

TruckBed transfers also require a clear approach to the rear area center
at admission and settlement. The [body panel check](game-122-NetTimedAction.md#panel-approach)
uses the same model coordinates. A lost approach cannot move an item
or publish a vehicle inventory delta. For on-foot access to seats or the
glove box Ruzoid checks the current edges to the corresponding seat area
center before admitting the transaction and again before settlement.
These checks use the [four local seat ordinals](game-081-VehicleEnter.md#carnormal-geometry).
Seated access uses the occupant's current generation and cabin route.
**UNVERIFIED** — exact client behavior when an obstacle splits a seat area.

In 42.23.0 `BaseVehicle.canAccessContainer` delegates to the part
script. `Vehicles.ContainerAccess.TruckBed` requires an on-foot player
in the loading area and an open lid on this installed car. Seat access
is from the same or a reachable cabin seat, or from the corresponding
exterior area through an open door. The glove box is accessible from
the front row or through the open front-right door from its area.

Ruzoid requires the current car square and a stopped car at admission
and again before the database job. It accepts a direct root transfer
for one carried record. It checks base capacities of 55, 20 and 5
weight units for the trunk, each seat and the glove box. A single item
of at most 50 can use an empty unoccupied seat. A seat holding more
than five units blocks seating. The first implementation uses base
weight timing without character speed or capacity bonuses and a 10 ms
minimum. A pending transfer reserves the whole car for inventory moves.
Failed storage or lost access yields no item change. The database worker
commits the character and the vehicle item together. Restart loads the
same item IDs. The full record includes all six containers and changes
use ordered item messages after commit. Moving-car transfers, nested
routes and live timing modifiers are **UNVERIFIED**.

## Physical access

Check each world endpoint from the accepted actor position before approval
and again before delayed submission. A newly blocked endpoint follows the
existing refusal path without an inventory write. See [stationary access](game-134-RequestItemsForContainer.md#physical-access).
The wire form does not change. Live handling of a door closing during
transfer is **UNVERIFIED**.

## Construction tool transfers

The owner may move a single pristine [tool](game-125-AddInventoryItemToContainer.md#pristine-construction-tools)
through the existing direct transfer forms. New general storage may
supply these records. The server uses the saved item weight, preserves
the full weapon suffix and rejects substitution of a plain item record.
The paired simple-item route excludes weapon records. The transfer
does not authorize a weapon stat change. **UNVERIFIED** on stock
traffic for these specific weapon transfers.
