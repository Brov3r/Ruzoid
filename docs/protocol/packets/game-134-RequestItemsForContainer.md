# RequestItemsForContainer

[Packet index](README.md#two-player-observations) · Game ID 134 · `86 00 86` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 17 | 1 | R | 30288 | 30288 |

Reference: `PacketTypes.PacketType.RequestItemsForContainer` and `RequestItemsForContainerPacket`. Observed sizes are samples, not protocol limits.

## Initial contents of a dead body

N30288 requests the contents of a corpse. The client sends the following
fields after the envelope, using big-endian integers.

| Type | Meaning |
| --- | --- |
| i16 | Connection-local player slot, zero in this request |
| u8 | [ContainerID](game-120-ItemTransaction.md) kind 1, dead body |
| i32, i32, i8 | Tile X and Y and signed floor Z |
| i16 | Nonnegative index in the square's static moving objects |

`RequestItemsForContainerPacket.processServer` ignores an absent or
already explored container. Otherwise it marks the container explored,
fills it and sends [125](game-125-AddInventoryItemToContainer.md) to
nearby clients. N30289 has the same target and seven item groups.
`ContainerID.findObject` resolves this index in a different list from
[132](game-132-RemoveItemFromSquare.md).

The [decoder test](../../../crates/protocol/tests/container_request.rs)
checks this pair. Ruzoid rejects this target because it has no authoritative corpse state.
Decoding alone grants no access and creates no open or close event.

## Stationary object contents

The Build 42.23.0 `RequestItemsForContainerPacket.write` sends the
connection-local player followed by `ContainerID.write`. For an indexed
container on a stationary object this yields a 19-byte envelope. The
supported client form uses i16 slot 0, u8 kind 4, i32 X and Y in tiles,
signed byte floor Z, i16 square object index and i16 container index
within that object. Both indices must be nonnegative. The first selects
the square's ordinary object list, distinct from the static moving
objects used by kind 1. `ContainerID.findObject` resolves the second
index on that exact object. Neither number establishes that a container
exists or authorizes creating one.

The stock `ItemContainer.requestServerItemsForContainer` requires a parent
on a square. The client's `ISInventoryPage.lua` marks an unexplored
container explored locally just after requesting it. The server checks its
own exploration state independently. A first request may produce an
[empty addition](game-125-AddInventoryItemToContainer.md#stationary-object-contents)
after filling. The request carries no open or close state.

In [V](README.md#yard-session-v), V202 and V946 each carry a 19-byte
kind-4 request for object 1, compartment 0. The last accepted tile can
lag behind the inventory panel. The next movement samples V206 and V948
reach the respective targets 56 and 287 ms later. No second request for
either target appears in V. The stock inventory panel marks a slot explored
when sending the request. See the [fixture tests](../../../crates/protocol/tests/container_request.rs).
Other target kinds except the corpse, UI retries and a close notification
remain **UNVERIFIED**.

## Interaction range

The Build 42.23.0 client filters nearby floor and container entries in
`ISInventoryPage.refreshBackpacks` before requesting their contents.
`IsoGridSquare.canReachTo` accepts its own square. Neighbors must share
its level and differ by at most one tile per axis. The client also checks
walls, windows, doors and stairs. `isWallTo` and `isEdgeElementTo` test
each endpoint's facing edges. A diagonal can therefore be obstructed by a
wall touching either endpoint, even when the other corner is clear.

Ruzoid checks [static interaction masks](../../../tools/map-discovery.md#interaction-masks)
when either endpoint is indexed. A known blocking edge precludes access
before disclosure and on revalidation. Dynamic obstacles and unindexed
areas remain **UNVERIFIED**. The packet supplies no trustworthy geometry.

## Ruzoid policy

Only a [server-known stationary slot](../../SERVER.md#stationary-containers)
in the active world can be disclosed. The generation must have entered
the world with a character and be at most one tile away on both axes
on the same floor, within [interaction range](#interaction-range).
The first permitted request queues one private 125 on
ordered channel 1, including for an empty container. Duplicate requests
on this generation do not repeat disclosure or initialize loot. Unknown,
unauthorized and distant requests have no disclosure or mutation.

Automatic lookup compares both indices and all three tile coordinates
against the server's Build 42.23.0 address catalog. Clients cannot supply
capacity, storage class, contents, seed or a substitute index. For a cold
slot, the tick validates access before scheduling a bounded SQLite lookup.
Requests for the same key share one load. The first successful transaction
persists the initial roll even when it produced zero items. A response
requires the original session still in range after the worker finishes.
Reopening uses the stored inventory without another roll. Resolving native
object order from base tiles and the stock UI sequence are **UNVERIFIED**
outside the observed slots.

The join queue can retain a validated stationary query until publication.
The tick may remember up to eight distinct catalog requests one tile
beyond reach for one second. This conveys no authority. Only an accepted
position within normal reach on the same floor can start the decision.
The resolved object revision must still match. Departure drops all interest.

In W182, two early queries preceded W189's initial chunk window.
W220 and W221 carried a populated slot and an empty slot. The player
confirmed visible contents at spawn and transfers through the inventory.

## Catalog loot

The first successful lookup may also return
[pristine supplies](game-125-AddInventoryItemToContainer.md#catalog-materials-and-supplies)
from the active dictionary. These use the existing single-instance
groups on ID 125. No new request fields, access rights or separate
client inventory edits accompany a supply roll. Contents and identities
are fixed on the SQLite worker before disclosure. The distribution is
Ruzoid policy. **UNVERIFIED** — live pickup of these additional items.

## Additional stationary storage

The Build 42.23.0 client constructs a primary container from the sprite's
`container` property. See `IsoObject.createContainersFromSpriteProperties`
and the object construction and decoration branches in `CellLoader`.
The same kind 4 request addresses ordinary storage outside the known loot
profiles. The map index must identify the exact square, object and local
container number. A room name or a client request cannot create an address.
Special objects whose construction or slot order is uncertain stay excluded.

Ruzoid tracks the additional addresses separately from its loot policy.
First access records an empty container transactionally and returns the
usual private [125](game-125-AddInventoryItemToContainer.md). Later requests
return saved contents, including items placed by players. A saved floor
drop takes priority until it has been removed. The same access, revision
and event checks apply. No new fields or response types are involved.

**UNVERIFIED** — live object ordinals across all new sites and the game's
original contents and capacity rules for these additional containers.

## Appliance storage and nearby devices

Build 42.23.0 `CellLoader.DoTileObjectCreation` inserts an oven, microwave,
barbecue or wood stove as an independent object before considering
countertop or wall attachments. `IsoStove` uses normal sprite container
creation. The `IsoBarbecue` and `IsoFireplace` constructors create their
primary compartment directly when the sprite specifies its capacity.
`IsoObject.createContainersFromSpriteProperties` preserves an existing
container. See also `ItemContainer.isItemAllowed` for category and tag
restrictions, including the separate rules for coffee makers and toasters.

For these checked constructors the usual stationary request can address
slot zero. Radio and television signal sprites occupy an object ordinal
but do not supply a storage compartment. This also resolves ordinary
storage on the same square. Existing window endpoints and furniture sites
remain reserved. Newly resolved slots start empty and use the same
transactional transfers and private contents response described above.

This only models storage. Turning appliances on, heating, fuel, cooking,
power consumption and live confirmation of every placement remain
**UNVERIFIED**. No activation or cooking response accompanies this request.
