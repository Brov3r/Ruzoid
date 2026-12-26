# Construction and demolition in Build 42.23.0

A changed square belongs to one world reset. The server combines the
[base object index](../tools/map-structures.md) with the latest absolute
replacement in SQLite. An unchanged world needs no import, sidecar or
separate game installation. Cargo reads the repository catalog to resolve
wooden sprite IDs by entity and tile direction. Updating the base map
requires regenerating the matching indexes during development.

## Playable scope

| Request | Server requirements | Committed effect |
| --- | --- | --- |
| [Destroy an object](protocol/packets/game-122-NetTimedAction.md#demolition-and-barricades) | Intact sledgehammer in the root inventory, matching object ordinal, correct axis and one of the two standing squares | Remove a verified single wall or a player-built wooden wall or frame. Keep an explicit removal for an original wall. |
| [WoodenWallFrame](protocol/packets/game-123-BuildAction.md#building-entities) | Hammer, Woodwork 2, two planks and two nails. One clear original floor or a removed base wall on the same axis. Supported floor on both sides. | Insert a hoppable edge at ordinal one. |
| WoodenWallLvl1, WoodenWallLvl2, WoodenWallLvl3 | Hammer, Woodwork 2, 4 or 6 respectively, two planks and four nails. Matching frame or lower wooden stage. | Replace the previous stage with a solid wall. The actor can skip an intermediate level when the recipe permits it. |
| BarricadePlanks | Hammer, one plank and two nails. A verified closed single door or a supported window on the requested side. | Add one plank to that side, up to four. The legacy timed action also requires an equipped hammer and plank. |
| [Unbarricade](protocol/packets/game-122-NetTimedAction.md#demolition-and-barricades) | Equipped hammer or crowbar, an existing board on the actor's side and space for the result | Remove the last plank, return one fresh inventory instance and keep the nails spent. Remove the special object after the last plank. |

The entity action uses the face number to choose the edge. For walls
and frames it must be 1 or 2. East and south plank faces select the
neighboring owner. The optional cursor sprite must agree when present.
An entity request must list the root inventory. Nearby containers confer
no spending authority. Only the authenticated root can supply materials.
A player standing on the other side cannot remove the near-side board.

The [object order scan](../tools/map-structures.md) identifies 116,312
simple wall candidates and 64,181,380 sole clear floors. These counts
precede live checks. A same-side board must append immediately after the
supporting object. An opposite-side board must fit immediately after a
sole floor. The scanner preserves 68 unknown positions. Missing terrain,
ambiguous ownership and edits that require renumbering unrelated objects
are ineligible. A physical square holds at most one independent edit.
A reset can hold 65,536 edited squares.

## Commit and replay

1. The tick checks ownership, timed reference, reach, floor, held items,
   materials, inventory capacity and reservations. It prepares the private
   replies and both projections. The [event decision](EVENTS.md) may change
   only the duration or veto the action.
2. Both sides are reserved until cancellation or settlement. The tick
   checks the same generation, stance, hands, tool, inventory and opening
   before submission. Only confirmed SQLite success changes [collision](COLLISION.md).
   The worker compares the previous shape and inventory and checks costs
   again. It changes the character, item identities and physical slot in
   one transaction. See [storage checks](protocol/packets/game-123-BuildAction.md#durable-placement).
3. The projection uses [132](protocol/packets/game-132-RemoveItemFromSquare.md#removing-construction)
   for removal and [129](protocol/packets/game-129-AddItemToMap.md#wooden-construction)
   for introduction on ordered channel 1. A surviving known stack gets
   [200](protocol/packets/game-200-ObjectChange.md#wooden-barricade-state)
   on channel 0. A new generation gets the full current stack. A rebuilt
   original wall requires removing its original sprite before introduction.
4. Movement and explicit chunk requests coalesce missed changes. The
   viewer tracks the last queued state by physical square, including
   removals missed while distant. A repeated request for the same state
   emits no additional insertion or removal. Replay checks up to four
   pending slots per viewer per tick. No replay invokes gameplay policy.

## Evidence and limits

[Server tests](../crates/server/tests/unit/udp/replication/items/building.rs)
exercise the packet dispatcher, timer, SQLite worker, collision, replay,
two-sided stacks, resource costs, veto, cancellation and rollback.
[Geometry tests](../crates/world/tests/unit/geometry/edits.rs) cover both
axes, including a basement. [Storage tests](../crates/server/tests/unit/profiles/inventory/building.rs)
cover conflicts with saved state and inventory identities.

**UNVERIFIED** with a stock client are the construction request variants,
appearance and interaction of the new objects, opposite-side orientation,
cross-channel timing of stack updates, retained client chunk caches and
simultaneous observations by two players. The construction tests use
source-derived messages. Existing traffic verifies only the shared formats.

Remaining work includes mixed object stacks, corners, multipart or
attached objects, metalwork, floors, roofs, stairs, dismantling, tool wear,
skill awards, material sources outside the root, damage over time,
recovered materials from damaged planks and complete entity component
saves. The privileged destruction packet is outside ordinary gameplay.
