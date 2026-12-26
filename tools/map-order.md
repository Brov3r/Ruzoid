# Static square object order

The offline scanner targets the unmodified Build 42.23.0 base map.
All three address families use the same zero-based index into a square's
object list. A layer number, a special-object index and a compartment
number are different keys. Neither coordinates nor room membership
participate in ordering.

## Evidence and rules

- `IsoCell` resolves LOTP layers via the cell's LOTH names. A missing
  sprite does not create an object. `IsoWorld.registerFakeJumboTree`
  registers a tree outside TDEF. Door pairs and damaged window variants
  are resolved before projecting a square.
- `IsoWorld` expands compound wall properties into directional cuts.
  `CellLoader.DoTileObjectCreation` gives explicit constructors priority
  over decorations. A pane and a separate frame are distinct. A matching
  frame attached to an existing wall adds no slot. The same applies to
  anchored countertops, floor overlays and matched wall overlays.
  Unmatched wall overlays and countertops stand alone. Southeast pillars
  have a dedicated attachment direction. Directional overlays can also
  use a matching window or garage door.
- A new opaque diamond floor can replace the first diamond floor. A
  transparent one keeps its own slot. Component-bearing floors require
  removal and reinsertion. A normal vegetation tree needs a natural
  floor, and a new tree supersedes an earlier tree on the same square.
- `IsoGridSquare.placeWallAndDoorCheck` places a later cut, door frame
  or priority wall immediately before the **last** existing door. A
  newly loaded door appends. This can change the address of previously
  encountered objects. `IsoGridSquare.FixStackableObjects` subsequently
  adjusts sprites and visual offsets without changing the order.

## Scope of verification

`map_order::resolve` projects one bounded stack. Ask for the ordinal
of the original layer only after processing all layers. Replaced and
attached layers have no distinct address. Access permissions, container
contents, lock state and whether a surface can receive glass are separate
decisions. A matching static address never authorizes an action on its own.

[Map audit](map-audit.md) compares emitted records with an independent
pass over the source map. The result describes initial placement. Changes
from player construction, procedural generation, mods and a live client's
current object list remain UNVERIFIED by this offline comparison.
