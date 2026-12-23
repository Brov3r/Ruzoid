# Discover stationary container candidates offline

This optional tool reads a local unmodified [Build 42.23.0](../docs/protocol/VERSION.md)
installation. It extracts candidate container addresses for the base map. The server
does not need the installation or this executable at runtime. The scanner neither
generates items nor verifies that a player may access the listed containers.

## Run from the repository root

Check the installed build against the reference before running. The scanner checks
the file formats and cell count. Those checks alone cannot identify the game build.
Use a new output file in an existing directory outside the installation.

```powershell
New-Item -ItemType Directory -Force target | Out-Null
rustc --edition 2024 -O tools/discover_map.rs -o target/discover_map.exe
& target/discover_map.exe 'C:\Program Files (x86)\Steam\steamapps\common\ProjectZomboid\media' target/slots.bin target/cartons.bin
```

Only use the output after a successful exit. The tool opens the destination
with exclusive creation after scanning and sorting. A write failure can leave
a partial file. Keep local inputs and temporary files out of source control.

## Output

Each headerless record contains nine bytes. The first seven uniquely identify a
stationary container. Records are sorted lexicographically by unsigned bytes,
including the raw elevation byte.

| Offset | Field | Encoding |
| --- | --- | --- |
| 0 | World X in tiles | Big-endian unsigned 16-bit integer |
| 2 | World Y in tiles | Big-endian unsigned 16-bit integer |
| 4 | Floor level | Signed 8-bit integer |
| 5 | Object index in the square | Zero-based byte |
| 6 | Container slot in the object | Zero-based byte |
| 7 | Ruzoid profile | Byte in the range 1–11 |
| 8 | Local capacity | Byte clamped to 1–32, default 16 |

The local profiles are 1 Wardrobe, 2 Dresser, 3 SchoolLocker, 4 GymLocker,
5 ClothingStore, 6 Storage, 7 Office, 8 Laundry, 9 Kitchen, 10 Fridge and
11 Bathroom. School and gym room hints distinguish lockers from general storage.
Selected room hints also specialize storage and counters. Capacities and profiles
are Ruzoid policy. The output contains no room names, sprite identifiers, textures,
item tables or raw game data.

The reference run processed 4,065 cells and found 220,260 unique addresses
on 202,124 squares, including 10,599 secondary slots. The 1,982,340-byte
output has SHA-256
`f22685409e82c19d1513c66e1643544a80c851d4a3970cda5390dcb8719217d0`.

The scanner recognizes a limited set of stacks. `IsoGridSquare.FixStackableObjects`
replaces an upper sprite in place, preserving the object index. Each level must
immediately follow the expected lower level of the same family. The tool checks
the container, original capacity and `StackReplaceTileOffset` against these
Build 42.23.0 definitions before limiting local capacity to 32.

| Sheet | Upper sprites | Offset by level |
| --- | --- | --- |
| `furniture_storage_02` | 24–27 | −8 |
| `carpentry_01` | 17–18, 20–21 | −1, −2 |
| `location_military_generic_01` | 2–5, 10–13 | −2, −4 |

A gap, repeated level or mismatched upper sprite excludes the whole square.
The extra addresses support stationary access only. Moving stacks would
require tracking the remaining objects and their updated indices.

## Optional carton sites

The third argument enables a separate file of six-byte records. Omit it to
produce the original slot file alone. The first five bytes have the same X, Y
and Z encoding and sort order as the slot file. Byte five is zero for a bare
neighbor. Other values select the original sprite in the following table.

| Value | Furniture | Sprite IDs in order | Candidates |
| --- | --- | --- | ---: |
| 1–4 | Cardboard box | 95248–95251 | 1,960 |
| 5 | Small wooden crate | 54307 | 23 |
| 6–7 | Wooden crate | 5136, 5139 | 2,451 |
| 8–11 | Military crate | 193536, 193537, 193544, 193545 | 56 |
| 12–15 | Small chest facing S, E, N, W | 95260–95263 | 285 |

The first pass requires one solid diamond floor and one movable single-tile
container at object index 1 and slot 0. It checks the original compartment
type and capacity, rejects tool requirements and permits a facing only on
the matching small chest. At most two `blends_street_01` markings 8–11 can
appear directly above the floor. `CellLoader` attaches these `FloorOverlay`
sprites without inserting another object, consistent with the V600 and V1158
[client requests](../docs/protocol/packets/game-122-NetTimedAction.md#moving-stationary-furniture).
All other additional layers exclude a movement candidate.
The floor excludes obstructions, height offsets, transparent and selected
natural or roof surfaces. See `IsoGridSquare.isFree` and `TreatAsSolidFloor`.
The second pass checks only cells containing the eight same-level neighbors
of these objects. It retains neighboring floors with no other objects.
Coordinates are unique even for overlapping neighborhoods or cell boundaries.

The reference scan found 4,775 single objects and 12,347 bare neighbors in
102,732 bytes. Of these objects, 4,539 have at least one listed bare neighbor.
The file SHA-256 is `eee734451915546958c5b7cc37af1f2fd3d4648f1722911ee8695662c865e26d`.
These are static candidates. Neither reachability, current occupants, container
contents nor a valid action is guaranteed. Recheck all live conditions before
moving furniture, including intervening walls and diagonal obstructions.

## Evidence and bounds

The following paths are relative to the read-only local `.decompiled/zombie/` tree.

- `iso/IsoWorld.java` and `iso/sprite/IsoSpriteManager.java` establish the tile
  definition order. Later definitions replace sprites with the same name.
  A property patch updates an existing sprite.
- `iso/IsoMetaGrid.java` supplies the version-one `LOTH` tile dictionary,
  inclusive level range and room rectangles. The tool reads only the needed
  portion of each header.
- `iso/IsoLot.java` and `pot/POTLotPack.java` describe the version-one `LOTP`
  chunk directory and square runs. Each cell has 32 by 32 chunks of 8 by 8 tiles.
  The chunk ordinal is local chunk X times 32 plus local chunk Y. Within a chunk
  the order is level, X, Y, with Y changing fastest. An empty run counts its
  first square. Each populated record has one reserved word before the tile IDs.
- `iso/IsoCell.java`, `iso/CellLoader.java` and `iso/IsoGridSquare.java`
  determine object placement. Supported squares begin with one solid floor.
  Ordinary objects consume an index. Floor decorations, resolved wall overlays
  and countertops attached to an earlier anchor do not. A light switch consumes
  an index even when its sprite has a wall overlay flag.
- `iso/IsoObject.java` assigns the primary container slot zero. A freezer on an
  object with a primary container uses slot one. A standalone freezer uses zero.
  Both use the local Fridge profile. `network/fields/ContainerID.java` resolves
  stationary objects by square, object and container indices.

The scanner expects 4,065 paired headers and packs under `maps/Muldraugh, KY`
with `fixed2x=true`. It discards the entire square for unknown sprites, unresolved
wall overlays, additional floors and selected special cases such as doors,
windows, trees, unsupported stack replacements and scripted entities. Unsupported container
types produce no primary slot.

**UNVERIFIED** — These source-derived candidates have not been exhaustively
matched to loaded client squares. Scripts, randomized basements, mods, gameplay
and saved changes can alter the object list. Validate each operation against
current world state and player permissions. A full input scan does not imply
coverage of every container.

## Standalone parser tests

The synthetic tests exercise file boundaries and placement rules without
accessing installed data or adding any packet coverage.

```powershell
rustc --edition 2024 --test tools/discover_map.rs -o target/test-discover-map.exe
& target/test-discover-map.exe
```
