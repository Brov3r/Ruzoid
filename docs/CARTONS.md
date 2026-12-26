# Empty boxes, crates and small chests

The [furniture cursor](protocol/packets/game-122-NetTimedAction.md#moving-stationary-furniture)
can pick up an empty container and later place it in a separate action. These operations
share a stable storage key. The key consists of the reset ID, original tile,
object index and compartment zero. Placement never creates a second loot
source. The container stays initialized at its original key even while the
object is elsewhere.

## Supported operation

Only a standalone object at index 1 above a floor qualifies.
Supported [carried items](protocol/packets/game-125-AddInventoryItemToContainer.md#carried-crates)
include cardboard boxes, small and ordinary wooden crates, military crates
and small chests with the original sprite, name and weight. The server resolves
the sprite from the map, checks the requested name and requires access
to the current empty compartment. A chest requires its original direction
on both pickup and placement. Other containers require an absent direction.
Placement consumes an owned root item outside both hands. The destination
must be the original address or a recognized clear floor at index 1.
Removal uses [132](protocol/packets/game-132-RemoveItemFromSquare.md#stationary-furniture).
Placement uses [129](protocol/packets/game-129-AddItemToMap.md#replacing-an-undamaged-cardboard-box)
and [126](protocol/packets/game-126-RemoveInventoryItemFromContainer.md).

The [offline scanner](../tools/map-discovery.md) recognizes 4,775 solitary
containers and 12,347 candidate clear floor tiles adjacent to at least
one of them. The 1,960 cardboard boxes include both street locations from
V600 and V1158, where the markings attach to the floor without taking a
slot. The selected floor must also be free of dropped items and other
storage when placing the container. The tick checks the spatial player index
before accepting placement and again before dispatching the write. Delivery uses a two-second server default
and a bounded [duration policy](EVENTS.md). A wrapped box cannot be used
as a bag, equipped or dropped through a generic item transfer.

A committed change invalidates every permission for the old location.
Nearby viewers receive the object update, while the actor also receives
the private inventory change. Entering the active chunk window schedules
the current differences against the base map. A placed box is already
explored, so entering interaction range can trigger a disclosure check
without another UI request. The stored loot key never comes from the
client. Returning to the original tile removes the map difference.

Ruzoid retains only pristine furniture. Repacking uses the same
server-built item form and [sprite-specific parameters](protocol/packets/game-129-AddItemToMap.md#placing-a-crate).
The [small chest](protocol/packets/game-129-AddItemToMap.md#placing-a-small-chest)
uses a nonblocking object with its own condition table. The reference
server can attach additional thumpable data on subsequent pickups.
No client-supplied mod data, health, custom label or lock is imported.
Support for those attributes requires a separate save variant.

## Collision after placement

The placement index marks all 17,122 origins and destinations for a live
lookup. The tick checks the committed furniture layout at that square.
A carried object has no footprint, including at the former address that
is still reserved for inventory purposes. Placing it restores the original
sprite's collision role at its new location. The same rule applies after
restart. Cardboard boxes and the supported crates block passage. Small
chests lack the solid and solid-transparency flags and remain passable.
These roles follow the same checked sprite properties as the glass
landing test and the `IsoChunk.calcPhysics` square classification.
Pending and cancelled changes never publish a new obstacle.

## Storage and recovery

The SQLite worker adds a sparse `cartons` table. An untouched object has
no row and revision zero. Odd revisions identify one player and one
carried instance. Even revisions identify one placed tile and object
index. Returning home keeps the revision, so an old pickup cannot
succeed again after a round trip. Unique indices prevent two changed
objects from sharing a tile or a carried ID within a reset.
SQLite triggers reject deposits into a carried box and new stationary
registrations on either its original or current tile.

For each move, the worker verifies the proposed save by applying the
expected inventory edit to the previous snapshot. It compares the
current character and furniture before committing. The latest stored
position survives the edit. The original slot must be initialized and
empty, and neither the original nor the active tile may conflict with
loose items or another stationary container. Pickup reserves the
instance in `temp.inventory_ids`. Placement consumes that same instance
and releases its reservation. These changes and the new revision share
one immediate transaction. A conflict or failed write rolls back all
changes.

At startup the character scan rebuilds item reservations. The location
scan rebuilds the layout from changed rows, checking origins, occupancy
and compartment state. A placed box can have acquired contents since
placement. A carried box must still be empty. Recovery must match every
carried package to its player's actual inventory before admission.

## Verification

[Captured pickups](../crates/protocol/tests/moveables.rs) check three real
client requests against exact object indices, directions and keys. The V600
and V1158 requests were declined before these sites were included. The
[world tests](../crates/world/tests/unit/furniture.rs) check these addresses,
empty contents and valid placement independently of the cursor.

[Two-session tests](../crates/server/tests/unit/udp/replication/items/cartons.rs)
exercise the owner and observer sequences, cancellation, policy edits,
lost range, repacking, fresh admission after movement and deposits at
the new location. A replay of W978 checks a pickup on the south-facing small
chest at `(15443, 2908, 0)` after emptying it, and rejects a forged direction.
The placement on `(15443, 2909, 0)` and other cursor scenarios are synthetic.

The [SQLite tests](../crates/server/tests/unit/profiles/inventory/cartons.rs)
use the original tile `(10608, 9964, 1)` and adjacent floor
`(10609, 9964, 1)`. They cover a round trip, competing pickups, a stale
revision after return, a failed write after releasing an ID, conflicting
floor items and inconsistent ownership at restart. These exercises use
synthetic characters in memory. They do not measure client behavior.

**UNVERIFIED** — live client acceptance of carried and placed furniture
records, observer ordering, additional object data on repeated moves
and presentation after a chunk reload.
The movement rules cover only approved single-tile boxes, crates and small chests.
Rotation, filled furniture and other sprites remain unsupported.
