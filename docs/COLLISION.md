# Physical movement and access

The [embedded terrain](../tools/map-collision.md) covers 4,065 file cells.
It contains 68 unknown squares. [Door and window barriers](DOOR_COLLISION.md)
and [vehicle footprints](VEHICLES.md#ground-collision-checks) are resolved
against the state of the current reset.

The target is the unmodified Build 42.23.0 client. The server owns the
last accepted position. It cannot infer an authorization to climb, vault,
fall or teleport from a prediction waypoint or animation speed.

## Evidence and scope

* `IsoGridSquare.CalculateCollide` distinguishes the west and north edges
  stored on a square from the east and south edges stored on its neighbors.
  It checks both intermediate squares at corners, uncovered water, floor
  support and stair orientation. Top stairs connect north or west to the
  landing one level higher. Parallel stairs at the same step connect sideways.
* `CollideWithObstaclesPoly.ChunkDataZ.init` expands wall segments and solid
  squares by 0.3 tile with a 0.198 tile bevel. It excludes transparent solids
  bordering a window or a low fence. Windows including frames and blocked
  doors remain obstacles to ordinary walking. The side edges of a stair run
  constrain movement. A lone `WallSE` rendering cut creates no collision edge.
  `IsoGridSquare.isAdjacentToEdgeElement` checks all
  four edges, including those owned by neighboring squares.
* `IsoGridSquare.canReachTo`, `isEdgeElementTo` and `isStairBlockedTo`
  distinguish adjacent interaction from stepping into the target. An
  intervening wall, blocking window or closed door matters. The contents
  of a solid counter can be reachable. Access also respects the original
  placement restrictions, visibility, item ownership and reservations.
* The [player report](protocol/packets/game-013-PlayerUpdateReliable.md#movement-collision)
  supplies XYZ. The tick checks every crossed square between accepted
  samples, including chunk boundaries. It validates stored doors and
  furniture at query time. Pending writes cannot open paths. The movement
  allowance is charged only on acceptance. A [private correction](protocol/packets/game-223-Teleport.md#blocked-step)
  uses the existing captured server format.

## Server policy

A straight segment is the only trajectory established by two reports.
Ruzoid sweeps its center with ordered grid crossings and tests nearby
obstacles against the beveled player footprint. A player already overlapping
a changed obstacle may move out without crossing its blocking edge.
Unknown traversed squares, unsupported level changes and missing floor
support deny a step. Only a connected stair landing authorizes walking
between levels. A small inward tolerance accounts for client float rounding
at large map coordinates. Updates on a vehicle use the vehicle owner.
A [blocked exit](protocol/packets/game-082-VehicleExit.md#obstructed-exit)
cannot move the player through an intervening wall. The three-second climb
lifetime and a 500 ms interval between private corrections are local policy.

**UNVERIFIED** with a live client are reconciliation after lost or coalesced
reports, tight corners, procedural changes, special traversal and stacked
stairs. A straight chord may cut a corner that the actual player rounded
between reports. Ordinary walking gives no permission to climb through
windows, vault fences or simulate a fall. [Committed construction](CONSTRUCTION.md) overlays the static index for
supported walls and barricades. Procedural basements remain outside this index.

## A single controlled crossing

[State 87](protocol/packets/game-087-State.md) records M9890 and M10063
supply successful entry into two special movement states. Both states
define a collision exemption between their start and end squares.
`IsoWindow.canClimbThrough` rejects an invincible, barricaded or closed
intact pane. Its helper also checks the destination for solid terrain,
water and usable footing. The fence state resolves the actual hoppable
edge. A report alone establishes none of these properties.

Ruzoid accepts the verified simple, one-edge, level-ground forms only.
The tick binds them to the last approved square and authenticated online
identity, checks the exact window ordinal or low fence and validates the
landing. It allows a single directed crossing for three active seconds.
The time limit is a Ruzoid bound on stale state. The client does not
guarantee an exit report. A different main state, moving away or leaving
the session invalidates this allowance. Retries cannot extend it. Every
movement sample still checks the current opening, both endpoints, the
other obstacles, vehicle bodies and the ordinary movement credit. An
opening or impact waiting on storage supplies no permission.

The server does not relay client-supplied state fields as authoritative
actions. **UNVERIFIED** are live timing and visual playback, injury
outcomes, counter traversal, sheet ropes, falling and other state variants.
