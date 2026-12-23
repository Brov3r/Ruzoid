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

The reference run processed 4,065 cells and found 213,547 unique addresses,
including 10,599 secondary slots. The 1,921,923-byte output has SHA-256
`1b43352212e4ec57e05ae3b8f3bfa387b752d9686913f69079a5f706ec2ba6ab`.

## Optional carton sites

The third argument enables a separate file of six-byte records. Omit it to
produce the original slot file alone. The first five bytes have the same X, Y
and Z encoding and sort order as the slot file. Byte five is zero for a bare
neighbor, or 1–4 for a carton whose sprite ID equals 95247 plus that byte.

The first pass requires exactly one solid diamond floor and one of the four
movable single-tile cartons with a capacity of 25, at object index 1 and
container slot 0. Additional layers, even floor overlays, disqualify the tile.
The floor excludes obstructions, height offsets, transparent and selected
natural or roof surfaces. See `IsoGridSquare.isFree` and `TreatAsSolidFloor`.
The second pass checks only cells containing the eight same-level neighbors
of these cartons. It retains only neighboring squares with the floor alone.
Coordinates are unique even for overlapping neighborhoods or cell boundaries.

The reference scan found 1,950 cartons and 4,738 bare neighbors in 40,128
bytes. Of these cartons, 1,825 have at least one listed bare neighbor. The
file SHA-256 is `d6601487161e89639f541a2c43b6df99cf961b28cb656ffb0f3c3c827ca34c8f`.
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
windows, trees, stack replacement and scripted entities. Unsupported container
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
