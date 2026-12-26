# Dynamic pedestrian barriers in Build 42.23.0

The simulation reads the west and north edges of the tile which owns the
object. An east or south crossing uses the adjacent owner. Both travel
directions see the same committed object. Bits 1 and 2 mean west and north.
The result has independent masks for an ordinary step and for reaching
through an aperture. Other terrain, wall, stair, height, distance and
ownership checks still apply.

## Client evidence

* `CollideWithObstaclesPoly.ChunkDataZ.init` tests `collideW/N`, a blocked
  door on that axis, and both `windowW/N` and `WindowW/N`. It also has
  separate stair and solid-object tests. `IsoDoor.TestCollide` skips an open
  door. `IsoDoor.isBlocked` checks closure or a barricade. Its
  `getSpriteEdge(false)` can rotate a drawn leaf toward another edge.
  That drawing direction does not enter these collision tests. A lifted
  garage or pivoted double door therefore contributes no new perpendicular
  obstacle. Independent walls on either side remain in force.
* `IsoWindow.TestCollide` blocks crossing the window edge regardless of the
  opening or damage state. The polygon test also covers empty frames.
  `IsoWindow.canClimbThrough`, `IsoWindowFrame.canClimbThrough` and
  `ClimbThroughWindowState` handle a distinct transition. An ordinary
  movement report does not authorize that action. A broken or open window
  alone cannot establish a valid climb, especially on protected glass,
  at a barricade or without valid landing geometry.
* `IsoGridSquare.canReachTo` requires the same floor and at most one tile
  per axis. Its `isEdgeElementTo` checks both possible paths on a diagonal.
  `IsoWindow.isBlocked` requires an intact closed pane or a barricade.
  A bare frame has no such pane. `isDoorBlockedTo` uses the same blocked
  door test as movement. `isWallTo`, `getWallExcludingList` and the
  stair-top checks are additional restrictions. In particular a cut wall
  can still prevent reaching through a smashed window.
  `HandcraftLogic` calls this reach test for nearby material sources.
  **UNVERIFIED** whether every container UI action uses exactly that path.

## State and limits

The terrain flags select the classes of obstacles to inspect. Ordinary
floor tiles require no lookup in an object index. The map indexes use the
full signed floor and object ordinal. Each single door uses its own key.
Garage members and double leaves share the first stationary member's saved
state. The original sprite determines the result where no change exists,
including on incomplete groups that cannot be operated. A verified swing
changes all four original edges together. The two moved middle leaves are
open, so they add no barrier at their destinations.

Explicit door snapshots also control collision when there is no permission
to operate the door. Window controls, impacts and the initially shattered
or removed glass identified by `CellLoader` are evaluated per ordinal.
Every intact closed pane on an edge must clear before that edge loses its
dynamic reach restriction. The frame continues to block walking. Protected
and inaccessible panes remain obstacles even when no action is available.

The lookup reads the last state published by the world owner, including
restored rows. Accepted reports, reserved changes and in-flight writes
have no effect before publication. No callback, I/O, allocation or new
gameplay decision occurs during the lookup. The enclosing movement or
item action owns its event. This projection grants no authority to open,
break, climb or loot. The tick checks [controlled crossings](COLLISION.md#a-single-controlled-crossing)
separately. Player-built barricades remain **UNVERIFIED**.
