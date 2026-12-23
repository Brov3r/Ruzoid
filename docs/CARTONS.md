# Empty carton persistence

The [furniture cursor](protocol/packets/game-122-NetTimedAction.md#moving-stationary-furniture)
can pick up a box and later place it in a separate action. These operations
share a stable storage key. The key consists of the reset ID, original tile,
object index and compartment zero. Placement never creates a second loot
source. The container stays initialized at its original key even while the
object is elsewhere.

## Supported operation

Only a standalone cardboard box at object index 1 above a floor qualifies.
The [carried item](protocol/packets/game-125-AddInventoryItemToContainer.md#carried-cardboard-boxes)
uses the original sprite in the range 95248–95251. The server resolves
the sprite from the map, checks the requested name and requires access
to the current empty compartment. The cursor must supply no facing.
Placement consumes an owned root item outside both hands. The destination
must be the original address or a recognized clear floor at index 1.
Removal uses [132](protocol/packets/game-132-RemoveItemFromSquare.md#stationary-furniture).
Placement uses [129](protocol/packets/game-129-AddItemToMap.md#replacing-an-undamaged-cardboard-box)
and [126](protocol/packets/game-126-RemoveInventoryItemFromContainer.md).

The [offline scanner](../tools/map-discovery.md) recognizes 1,950 solitary
cartons and 4,738 candidate bare floor tiles adjacent to at least one of
them. The selected floor must also be free of dropped items and other
storage when placing the box. The tick checks the spatial player index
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

Ruzoid retains only pristine cartons. Repacking one uses the same
server-built item form and fixed object parameters. The reference
server can attach additional thumpable data on subsequent pickups.
No client-supplied mod data, health, custom label or lock is imported.
Support for those attributes requires a separate save variant.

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

[Two-session tests](../crates/server/tests/unit/udp/replication/items/cartons.rs)
exercise the owner and observer sequences, cancellation, policy edits,
lost range, repacking, fresh admission after movement and deposits at
the new location. They use synthetic cursor packets.

The [SQLite tests](../crates/server/tests/unit/profiles/inventory/cartons.rs)
use the original tile `(10608, 9964, 1)` and adjacent floor
`(10609, 9964, 1)`. They cover a round trip, competing pickups, a stale
revision after return, a failed write after releasing an ID, conflicting
floor items and inconsistent ownership at restart. These exercises use
synthetic characters in memory. They do not measure client behavior.

**UNVERIFIED** — live client acceptance of carried and placed carton
records, observer ordering, additional object data on repeated moves
and presentation after a chunk reload.
The storage rules cover only approved single-tile cartons. They do
not establish support for rotation, filled furniture or other sprites.
