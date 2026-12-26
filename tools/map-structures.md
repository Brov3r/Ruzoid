# Static object counts and single-wall ownership

Build 42.23.0 uses a shared object vector on each square. The
[order scanner](map-order.md) resolves every initial load stack,
including replacements and attached decorations. A hole inside an
existing source floor starts with zero objects. Outside the loaded
map or with unresolved terrain, no index can be authorized. A static
address is never sufficient to authorize a live edit.

## Insertion and removal

- `IsoGridSquare.AddSpecialObject` and `AddTileObject` pass the proposed
  slot through `placeWallAndDoorCheck`. A new wall with a cut, a door frame
  or a wall-priority object can precede the last door even when asked
  to append. A door can instead be moved after an existing wall.
- `IsoBarricade.getNewBarricadeIndex` proposes the slot just after its
  target on the same square. Across the edge, a matching curtain takes
  precedence. Without such a curtain, it proposes the slot just after
  the last solid floor, or append when there is no such floor.
  An opposite square with one object, a solid floor, and no stairs
  cannot have a curtain or a later object to renumber.
- Removing one ordinary object from a square keeps earlier ordinals
  unchanged and decreases every later ordinal by one. Runtime owners
  must account for prior changes, including items, moved furniture,
  glass, barricades and other construction.
  The original count is not a permanent insertion index.
- `IsoWorld.LoadTileDefinitions` gives `WallW` and `WallN` both fixed
  collision and a render cut on their respective axes. The type is
  `wall`. A cut alone cannot identify a destructible wall.

## Single-object destruction

`ISWorldObjectContextMenuLogic` checks the collision flags when
selecting a target. The client's shared `ISDestroyStuffAction` validates
an unbroken sledgehammer and the distance to the square center on each
horizontal axis. The ordinary duration is 300 minus ten times Strength.
Its completion checks `IsoGridSquare.getWall` to resolve the actual side.
Corners may require replacement. A pane can become the target. Attached
objects on the host or opposite side and multipart assemblies can each
require additional removals. A plain wall without these consequences
takes the ordinary single-removal branch.

The scanner requires an unambiguous floor at ordinal zero and an opaque
single-axis wall at one. Only the explicit wall properties, non-glass
material, wall painting and burnt replacement metadata qualify.
`CellLoader.DoTileObjectCreation` attaches a `FloorOverlay` to an
existing floor and a matching `WallOverlay` to the wall's visual list.
Both consume no separate object slot. Independent attachments or
an unmatched overlay are unsafe. Any object on the host beyond
this pair, any competing opening, or an unresolved or unsafe opposite
side excludes the wall. Both the fixed collision and the matching cut
belong to this one removable object. The floor and unrelated flags stay
intact. The immutable index does not authorize an event or mutate a
world. The gameplay owner must revalidate current state on both sides.
Live object order after procedural changes remains UNVERIFIED by this
static pass.

## Random access

`RZS1` addresses 256-tile source cells and signed levels through a
directory. A plane contains sixteen groups of 64 chunks. A uniform
group needs just its value. Mixed groups contain a dense or sparse
array of one-byte descriptors and independent payloads for each 8×8
chunk. Two-value chunks use the [terrain](map-collision.md) subset
rank or a literal mask. More diverse chunks use sparse deviations, two
bitplanes with extra nibbles or full nibbles. No path reads earlier
groups, unpacks a complete plane or consults the game at runtime.
Counts 0 through 10 are literal. A west or north wall candidate uses
11 or 12 respectively, both counts of two. Value 15 marks unresolved
placements. An eligible wall still requires a verified opposite floor.
The scanner rejects larger counts instead of truncating them.

## Reproduction and checked coverage

After generating `cells.bin` and `terrain.bin`, select a new output
path outside the game installation. The existing base map and terrain
are read-only. Neither the scanner nor an installation is required
for a normal Cargo build or server start.

```powershell
rustc --edition 2024 -O tools/discover_map.rs -o target/discover_map.exe
& target/discover_map.exe --structures $media crates/world/data target/structures.bin
Get-FileHash target/structures.bin, crates/world/data/structures.bin
```

Two full passes over the authorized client produced identical results.
The checked file has 13,404,880 bytes and SHA-256
`c3b1456cb976748c652e00519805d95fe8bd14d94e2d87fe8135a391c4349279`.
The generator verifies every encoded chunk against the world decoder
and rechecks both extremities of each chunk through its directory.

| Initial placement fact | Positions |
| --- | ---: |
| All positions in 7,249 declared planes of 4,065 source cells | 475,070,464 |
| Known object counts from zero through ten | 475,070,396 |
| Known empty object lists | 216,229,295 |
| Exactly one object | 74,434,085 |
| Of those, a lone clear floor with no mutable furniture role | 64,181,380 |
| Exactly two objects, including both wall candidate codes | 183,420,433 |
| Unresolved terrain, no count or edit permission | 68 |
| Single-wall candidates before the opposite-side check | 249,969 |
| Supported west / north walls | 53,319 / 62,993 |

The 116,312 supported walls include 79,797 on level zero. Other
verified examples occur from level −17 through +27. Static ownership
does not establish the tool, facing, reach, recent changes or other
live requirements.

The world tests verify the bounds of all 90,855 original door members
and 104,845 panes. Of these, 70,378 single doors and 52,202 panes have
their ordinal in the last slot of the host list. No later object
would be shifted by an ordinary append there. The corresponding
opposite squares pass the one-floor check for 56,538 single doors and
45,940 panes, independently of whether the host permits an append.
The gameplay owner separately checks permission to barricade.
Of 284,929 stationary storage slots, two occur on unresolved terrain
and have no authorized count. All other storage ordinals are in bounds.
