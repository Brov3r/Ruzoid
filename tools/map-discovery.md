# Discover stationary container candidates offline

This optional tool reads a local unmodified [Build 42.23.0](../docs/protocol/VERSION.md)
installation. It extracts candidate container addresses and static interaction
limits for the base map. The server
does not need the installation or this executable at runtime. The scanner neither
generates items nor verifies that a player may access the listed containers.

See [square object order](map-order.md) for shared address rules,
[the independent map census](map-audit.md) for all-floor denominators,
index comparisons and unresolved layers, and [static object counts](map-structures.md)
for insertion slots and independently removable walls.

## Single doors across floors

Run `target/discover_map.exe --doors $media target/map-doors.bin` after
checking the installed version. The destination must be new. Records sort by
unsigned bytes and contain X and Y as big-endian unsigned 16-bit integers,
one signed floor byte, one zero-based object ordinal and a flag byte.
The low two bits select west (1) or north (2). Bits 2 and 3 mark an
interior on the host and opposite square respectively. The room pass keeps
rectangles crossing cell boundaries and omits `emptyoutside` as in
`IsoMetaGrid` and `IsoMetaChunk.getRoomAt`. Bit 4 requires a supported
static host without a solid, solid-transparent or tree obstruction, and a
normal 500-health leaf without forced locks. Bit 5 identifies the open
member of the sprite pair derived by `IsoWorld.setOpenDoorProperties`.
When bit 4 is clear, the two highest bits describe the additional
single-leaf profiles checked after projecting the object list.

| Bits 7–6 | Profile | Addresses | Initial access |
| --- | --- | ---: | --- |
| 00 | No additional control | | Original checks only |
| 01 | Ordinary leaf, health 500 | 1,106 | Room side or already open |
| 10 | Gate, health 100 | 43 | Room side or already open |
| 11 | Climbable gate, health 100 | 1,862 | Both locks clear on toggle |

These profiles check the leaf itself for the fence name, forced locking
and `HoppableW` or `HoppableN`. A surviving solid, transparent solid or
tree at the host disqualifies all three. The client can clear the locks
on a climbable gate without an indoor room. The other profiles preserve
the distinction between approaching an unlocked door and opening from
inside. See [single leaves and double doors](../docs/protocol/packets/game-197-SyncIsoObject.md#additional-single-leaves-and-double-doors)
for the action, persistence and delivery rules.

`CellLoader.DoTileObjectCreation` inserts a single leaf as a special object.
Only independent objects advance its ordinal. A later wall or frame can
still move it forward according to `IsoGridSquare.placeWallAndDoorCheck`.
Unresolved insertion order and multipart doors do not qualify.
`IsoDoor` can randomize both lock flags even indoors. No initial unlock
is inferred. Interior access follows `IsoDoor.canBeOpenFromInside` and
`ToggleDoorActual` only after runtime checks including barricades, vehicles,
current state and the actor's position. No sprite, script or room name is
included in the output.

The `DoubleDoor1` and `DoubleDoor2` wall hints do not make an independent
leaf multipart. The constructor and `IsoDoor.getDoubleDoorIndex` inspect
the leaf's own `DoubleDoor` property. A southeast pillar participates in
wall order. Its trim requires a preceding southeast pillar. Unmatched
wall trim becomes an object of its own. The first regular diamond base
can be resurfaced before any other object without creating another floor ordinal.
For a replacement after a wall and before the leaf the supported subset
also requires explicit floor attachment on both bases.
The loader uses the first solid floor and exempts transparent surfaces
from this replacement rule. Ordinary freestanding rug placements consume
one slot even when their pickup uses a custom item. An independent
window frame and pane on a perpendicular wall can share the host. A
combined frame with glass contributes just one object. Both layouts
require an unambiguous cut axis and no prior wall on the frame edge.
A bare wall frame and a permanent frame-free shop pane each count as
one object. A conflicting frame on the same axis or a later solid
crate stack retains its address without granting ordinary controls.

The Build 42.23.0 file holds 77,937 single leaves in 545,559 bytes.
Its SHA-256 is
`439ceec4b27ecc8dc133d4a8bf13a8830b3bd0460d2d0d521a5f448ad67dbc47`.
Of 73,199 original eligible addresses, 53,572 have rooms on both
sides, 8,469 on the host alone and 10,925 only across the leaf. Of
the 233 remaining addresses, 101 are initially open. This leaves 73,067
addresses with a verified side or initial opening. The 3,011 additional
profiles raise the total to 76,078 single-leaf controls. Both old door
files still reproduce their 24,410 ground keys and 24,208 control directions.

## Multipart door panels

The optional third path in
`target/discover_map.exe --doors $media target/map-doors.bin target/door-panels.bin`
enables a separate index of double-door and garage panels. The two
indices share the object ordering pass. Only the leaf's own declaration
identifies a panel. Frame decorations and cutaway hints do not qualify.
Both indices sort on the same six-byte address. In the panel flag byte,
bit 0 selects west (0) or north (1), bit 1 preserves the garage's
`InteriorSide` property, and bits 2 and 3 record the same two independent
room memberships as single doors. The upper nibble represents one of
these original sprite roles.

| Value | Family | Member | Initially open |
| --- | --- | --- | --- |
| 1–4 | Double door | 1–4 | No |
| 5–8 | Double door | 1–4 | Yes |
| 9–11 | Garage | Left edge, middle, right edge | No |
| 12–14 | Garage | Left edge, middle, right edge | Yes |

`IsoWorld.setOpenDoorProperties`, `IsoDoor.getDoubleDoorIndex` and
`getGarageDoorIndex` establish the open variants. Closed double doors
progress along increasing X for north edges or decreasing Y for west
edges. Opening moves the middle members one square perpendicular to the
outer members. `IsoDoor.getDoubleDoorObject` finds each part on its
actual footprint and checks its direction and normalized member index.
Garage sections follow the same longitudinal order. As shown by
`getGarageDoorPrev` and `getGarageDoorNext`, there can be more than
one middle section, so membership cannot be inferred by grouping every
three consecutive rows.

`CellLoader.DoTileObjectCreation` clears the initial double-door locks.
Garage doors start locked exactly when closed and are not key-locked.
For a garage, `ToggleDoorActual` tests the actor's side against
`InteriorSide` separately from building room membership. These static
records do not authorize a single-leaf toggle. Changing a whole group
requires live member states and the family-specific obstruction test,
including vehicle intersections. Open double-door movement also needs
new object-list positions for the two displaced members.

The panel file contains 12,918 records in 90,426 bytes with SHA-256
`89347b15ab55337c31ee80f17512b640b66622857edc7a3b8362f49f9b14a55a`.
Of 9,629 garage sections, 9,545 form 2,898 complete garages, 457 of
them initially open. The widths of 2, 3, 4, 5 and 6 sections have
362, 1,340, 1,182, 11 and 3 assemblies respectively. The other 84
sections retain only their address. The remaining 3,289 panel records
belong to double doors. There are 528 complete closed groups and 1,177
other panel addresses, including 68 initially open members. Incomplete
and inconsistent groups grant no collective control.

### Double-door sweep

Appending `target/double-controls.bin` after the panel path produces
one six-byte record per eligible, initially closed assembly. The five
coordinate bytes identify member 1. Bit 0 selects a north edge, bit 1
selects health 100 instead of 500, and bits 2 and 3 record indoor
membership of the destinations of members 2 and 3. Other bits are zero.
This additional pass reads the relevant cells across source boundaries.
No object names or pictures enter the result.

`IsoDoor.isDoubleDoorObstructed` and `hasSomething4x4` check two adjacent
2×2 areas. The supported sweep requires diamond flooring on all eight
squares. Floor attachments and replaced floor layers must consume no
extra object slots. Only the four corresponding closed panels may add
objects. Solids, transparent solids, trees, water, other wall edges,
unknown layers and overlapping sweeps are excluded. Both original and
alternate sprites have to agree on the family, health and member.
The closed panel's own matching `DoorWallN` or `DoorWallW` faces outside
the swept area. `IsoDoor.isSomethingTo` inspects the interior edges from
the northwest corner of each 2×2 area. A crossing cut or a separate wall
therefore remains excluded.
`getSpriteEdge(false)` must put the opened sprites on the outer edges.
The client uses member-dependent sprite displacements of 5,3,4,4 for
north-facing leaves and 4,4,5,3 for west-facing leaves. The constructor
assigns fence sprites health 100. Forced locks with the special 2000
health profile are excluded.

`IsoDoor.toggleDoubleDoorObject` keeps members 1 and 4 fixed, removes
the two middle objects and appends their replacements on the inward
neighbors of members 1 and 4. The reverse transition appends them
to the original two squares. In this profile both directions preserve
ordinal 1 after the sole floor and move no other object. The replacement
keeps the original north flag. This static proof leaves vehicle and
mutable object intersections, loaded chunks and current state to the
live action owner. An open bit by itself cannot move a panel.

The 2,016-byte control file has SHA-256
`4feb46573ce8781e7905a265e5236ee0073123eeb6479aff415a46620839efab`.
Exactly 336 of the 528 complete groups pass this proof. All have
health 100 and ordinal 1 on every member. The 2,688 swept squares
are disjoint. Of the 336 assemblies, 198 stay within one chunk, 118
span two and 20 span four. The server must consider the entire swept
area, including cells without a door in the current configuration.
Live replay across chunk boundaries remains **UNVERIFIED**.

## Run from the repository root

Check the installed build against the reference before running. The scanner checks
the file formats and cell count. Those checks alone cannot identify the game build.
Use a new output file in an existing directory outside the installation.

```powershell
New-Item -ItemType Directory -Force target | Out-Null
rustc --edition 2024 -O tools/discover_map.rs -o target/discover_map.exe
& target/discover_map.exe 'C:\Program Files (x86)\Steam\steamapps\common\ProjectZomboid\media' target/slots.bin target/cartons.bin target/reach.bin target/windows.bin target/pane-sides.bin target/doors.bin target/door-controls.bin target/window-controls.bin target/visuals.bin target/cells.bin target/window-interiors.bin target/facade-panes.bin target/unstocked.bin target/troughs.bin target/racks.bin
```

Only use the output after a successful exit. The tool opens the destination
with exclusive creation after scanning and sorting. A write failure can leave
a partial file. Keep local inputs and temporary files out of source control.

## Complete base map cells

The optional tenth file, `cells.bin`, is a 630-byte coverage bitmap.
Each of the 63 rows uses ten bytes. For a 256-tile cell at X, Y, test
bit X modulo eight, least significant first, in byte Y × 10 + floor(X / 8).
Only X 0–77 and Y 0–62 are supported. The last two bits of each row must
be zero. The scanner sets a bit only once, after all 1,024 chunks, including
empty runs, pass the structural checks and consume the lot pack exactly.
It writes this file last, after processing all 4,065 distinct cells.
The SHA-256 digest is
`3768c1486c6bdf0f92cd521cf3eb0fc22741c956429423a2050d1842884d47a8`.

The [server grid](../docs/protocol/packets/game-039-ServerMap.md)
counts four server cells along each source-cell axis. A single set bit
therefore confirms sixteen complete groups of 64 chunks. No tile contents,
terrain, object names or game files are stored in the bitmap.

## Object appearances

The optional ninth file, `visuals.bin`, stores sorted six-byte addresses.
The first four bytes are two unsigned big-endian ground coordinates X and Y.
The fifth gives the object index and the last identifies one of three families.

| Family | Qualifying object | Count |
| --- | --- | ---: |
| 1 | Indoor plant variant 7 directly above a plain floor, with no other layers | 518 |
| 2 | Industrial fridge facing south, variants 22 or 40 | 28 |
| 3 | Industrial fridge facing east, variants 23 or 41 | 43 |

Fridges must be last in the layer stack with no compressed object indices.
The existing address scan must also have admitted the primary compartment
at that exact index. The Build 42.23.0 output occupies 3,534 bytes.
The SHA-256 digest is
`fe8842ea9fe69f0430ae48174961e573e14de24a3317abf1d1fda3149019fa73`.
See [plant initialization](../docs/protocol/packets/game-205-UpdateItemSprite.md)
and [fridge overlays](../docs/protocol/packets/game-211-UpdateOverlaySprite.md).
The index contains no graphics, object inventories or random state.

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

The reference run processed 4,065 cells and found 284,929 unique addresses
on 259,681 squares, including 10,769 secondary slots. The 2,564,361-byte
output has SHA-256
`14ed1321aa45c2f58d4438ebd235b9c1f79bffe4bf49c8e158afc5756c875da0`.

The thirteenth output `unstocked.bin` enables additional ordinary storage.
Each sorted row has one bit, least significant first. A set bit marks a
Storage or Fridge slot that never generates items, regardless of room hints.
The [first access](../docs/protocol/packets/game-134-RequestItemsForContainer.md#additional-stationary-storage)
creates an empty slot only after checking for saved contents and loose
placements. Omitting the thirteenth output retains the original narrower
address set to avoid accidentally giving new slots a loot rule.

The original policy pass uses the sprite's container property, subject
to strict ordinal and attachment checks. It initially excluded 93 of
26,985 additional candidates that overlapped ground window landings.
The remaining 26,892 have a set bit. A second pass now handles objects
that coexist with glass. Movable furniture sites retain their reservation.

The [appliance pass](../docs/protocol/packets/game-134-RequestItemsForContainer.md#appliance-storage-and-nearby-devices)
accepts independently constructed objects with consistent sprite declarations.
The [independent census](map-audit.md) confirms 19,723 more addresses.
That includes 9,347 ovens, 2,822 microwaves, 150 wood stoves, 556 charcoal
and 495 propane barbecues. The remaining 6,353 slots belong to other objects
on squares with these appliances or a separate radio or television. A signal
alone claims no slot. The additional pass rejects mixed freezers, scripted
entities and conflicting constructors. Lamp discovery retains its original
stricter basis.

The [shared object pass](../docs/protocol/packets/game-134-RequestItemsForContainer.md#shared-object-order)
resolves another 18,054 addresses, including 390 refrigerated compartments.
The policy pass and the ordered projection must agree on every existing key.
All 266,875 previous keys and access masks survived the transition. Exactly
one previously stocked key had identified shelving at the ordinal of an
independent wall-mounted fireplace. Its default capacity changes from 10 to
20 for fresh discoveries, and it starts empty. Shelving at the next ordinal
also starts empty. Existing saves retain their contents and capacity under
the original key. The 35,617-byte bitmap marks 64,670 slots and has SHA-256
`1b16b69d85f819c3855af6f53a66c58f711552156ff7d4676779b9c3bf83502d`.

The optional fourteenth output `troughs.bin` accounts for the remaining
2,874 [passive declarations](../docs/protocol/packets/game-134-RequestItemsForContainer.md#passive-trough-references)
in the [independent census](map-audit.md). Each eight-byte record contains
X and Y as big-endian unsigned shorts, a signed floor, the object ordinal
and two unsigned displacements. The 2,223 typed owners use (0,0). The 231
resolved members use a positive horizontal or vertical displacement to
the unique same-grid owner, including across source cells. A missing or
ambiguous owner uses (255,255) for four members. The 416 declarations
without the typed class use (254,254). This is separate from slot discovery.
The 22,992-byte file has SHA-256
`4b1ee9905334aa379653c2bda5a1cc05c3b2cbd3be4a0a404d09180cd531d818`.

The optional fifteenth output `racks.bin` records each physical
`clothingrack` before room names influence loot policy. Its 3,689
sorted unsigned 24-bit big-endian integers are zero-based row numbers
in `storage.bin`. Of these, 3,625 have the ClothingStore policy and
64 start empty. The [deposit restriction](../docs/protocol/packets/game-120-ItemTransaction.md#clothing-rack-deposits)
does not apply to ordinary counters in the same room. The 11,067-byte
index has SHA-256
`dfb9b15c3f8c436906e8c28312ebc9fb8e6ca9b10e83651f60bf100bec4d673f`.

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

## Ordinary doors

The optional `doors.bin` output records ground-floor addresses for
[ID 215](../docs/protocol/packets/game-215-ChunkObjectStateResponse.md#door-snapshots).
Each sorted four-byte key uses unsigned big-endian X and Y in tiles.
The high bit of X distinguishes object index 3 from 2. Only X below
32,768 can be represented. There are no sprites or lock values here.

`CellLoader.DoTileObjectCreation` inserts an ordinary door after its
supporting wall and optional separate frame. `IsoGridSquare.placeWallAndDoorCheck`
can reorder later walls. The scanner accepts a plain floor, one matching
door wall, an optional attached frame and a single attached door. A
matching wall overlay and a floor overlay use their existing anchor.
A final floor rug leaves the earlier door index intact. Unsupported
layers, double doors, gates and garage sections are excluded.
The [client reports](../docs/protocol/packets/game-197-SyncIsoObject.md#two-reports-for-one-door)
at (10768, 10267) and (10769, 10277) confirm index 3 in two such stacks.
This filter cannot establish the mutable lock, obstruction or key identity.

The reference scan found 24,410 addresses, 14,135 at index 2 and
10,275 at index 3. The 97,640-byte file has SHA-256
`19df4199cb7f6e54cf9cc7ad3438fce0868683313e62044516cee3487ea0dfda`.
For every address shared with the local Build 42.23.0 ID 215 recording,
the object index and Door hash matched. This cross-check covered 83
records at 51 unique addresses. Other indexed stacks rely on the same
construction rules. No door intersects a supported window or container
site. The run reproduced the five earlier indexes byte for byte.

The optional `door-controls.bin` stores a two-bit edge in that same
address order, least significant pair first. Value one points west
(12,438), two north (11,770) and zero excludes 202 addresses from
[ID 197 interaction](../docs/protocol/packets/game-197-SyncIsoObject.md#authoritative-ordinary-doors).
The filter excludes static solid and solid-transparent objects, trees,
forced locks, fences and hoppable edges. See the sprite constructor of
`IsoDoor` and `IsoDoor.isDoorObstructed`. Additional mutable checks
are required at runtime. Both doors observed above point north.
The 6,103-byte file has SHA-256
`8e1be60e4496e66b711eb1097489ebda65c451f8971f9067b1fad7900caf3b77`.
Generating it reproduced all six earlier indexes byte for byte.

## Window and curtain controls

The optional `window-controls.bin` uses two bits per window in the
order of the legacy list followed by the additional two-sided list.
The low pair comes first. The filter requires an intact pane with
`OpenTileOffset` 2 or 32 and no `WindowLocked`, following the sprite
constructor of `IsoWindow`. Value one marks 7,505 such panes without
another object after them. Value two marks 4,611 with exactly one
movable, edge-matched west or north curtain immediately after the pane.
All 60 matching movable west and north window curtain definitions lack
`AttachedToGlass`. A strike leaves this object in place under
`IsoGridSquare.removeGlassAttachments`.
Other arrangements have value zero. Saved locks, barricades, health,
openings and alarms remain authoritative.

The [household run](../docs/protocol/packets/game-197-SyncIsoObject.md#intact-window-and-attached-curtain)
confirms indices 3 and 4 for the west pane and curtain at (10720, 10630).
The 6,974-byte file has SHA-256
`b72bae8c8561fe4efe1dc4c2407e89a27f4a371f6f9b9075f181242094adc599`.
All seven existing indices were reproduced byte for byte.

## Window interiors

The optional eleventh output `window-interiors.bin` uses the same address
order and two-bit packing as the curtain controls. Bit zero identifies
the host in a ground-level room. Bit one identifies the western or
northern neighbor in a room. Both require an intact operable pane
without `WindowLocked` and a verified object prefix. Later decorations
or furnishings do not change a preceding pane's object index. Only the
stricter curtain index above can authorize a curtain.

Room rectangles come from the cell header regardless of storage
profile. The server also checks the existing obstruction bits for each
side. An unrecorded pane can first be opened only on the confirmed
indoor side. No random lock, player position, artwork or room name
is stored in the mask.

The 6,974-byte file identifies 14,405 hosts, 12,731 neighbors and 78
two-sided interiors before obstruction checks. Its SHA-256 is
`cd98f0d5a464dcf575d2ed2edab45d1216a0aacc7444ff6ccdb4470a20dc00f9`.
All ten preceding outputs were reproduced byte for byte.

## Packaging and runtime lookup

The [world build script](../crates/world/build.rs) reads the verified
address indexes from the repository. It checks row lengths, unique key
order, floors, slot and policy fields, furniture variants and the number
of interaction masks. It then packs each index in Cargo's output directory
and uses the [runtime decoder](../crates/world/src/storage/packing.rs) to
compare every restored byte with the original. A mismatch fails the build.

| Index | Source bytes | Embedded bytes |
| --- | ---: | ---: |
| Storage slots | 2,564,361 | 596,664 |
| Furniture sites | 102,732 | 33,512 |
| Indoor floor runs | 912,720 | 389,333 |
| Single doors | 545,559 | 224,515 |
| Multipart panels | 90,426 | 33,882 |
| Supplemental windows | 613,128 | 199,886 |
| **Six packed streams** | **4,828,926** | **1,477,792** |

These are payload sizes before executable linking. The packed streams save
3,351,134 bytes. The masks, original ground-level lists, passive trough
records (22,992 bytes), rack references (11,067 bytes) and
reversible double-door roots (2,016 bytes)
remain separate. Cargo checks that the loot mask has the expected
length and each set bit refers to an eligible storage or refrigerated
compartment. Padding bits must be zero. No new dependency, game
installation or scanner run is required for Cargo.

The five-byte coordinate key becomes the unsigned difference from its
predecessor, starting at zero. Each stream has three fixed tables sorted
by decreasing frequency, then by byte order. Codes 0–127 identify a
complete common row. Other rows use a delta code 128–254 or 255 and
an unsigned base-128 literal, followed by a suffix code 0–254 or 255
and the original suffix. The suffix holds four bytes for a slot and one
for a furniture site or a run. Door leaves and panels use two bytes.
Supplemental windows use three.
New combinations can always be stored literally.

[Bootstrap](../crates/server/src/bootstrap.rs) restores all six arrays
before starting Tokio, with 4,828,926 bytes of restored records per
process. The separate [startup cache](../docs/SERVER.md#standalone-startup)
holds only terrain and structure directories. Binary search retains the
original row order and mask offsets. Single-address searches allocate
nothing after initialization. Resolving a garage builds a bounded list
of up to six members. Direct library callers can prepare the same arrays with
`world::storage::prepare()` before starting time-sensitive work.

Run the timing test by itself for a cold initialization. It checks every
slot index in each of seven sweeps and reports median search times.

```powershell
cargo test --release -p world --lib storage::tests::index_cost -- --ignored --nocapture
```

Before the storage expansion, one Windows release run took 2.335 ms to restore both arrays. A sweep
of 220,260 successful slot searches took 23.037 ms on the original
bytes and 23.735 ms through the shared restored array. These local
measurements exclude simulation, network and database work.

The 2026-12-26 release check with the door index present measured
1.982 ms for the same two arrays. The median full sweep took 22.329 ms
on the original bytes and 23.308 ms on the restored array. This test
measures storage lookups only.

With the earlier 266,875 slots the five-stream restore took 4.830 ms.
The median sweep took 27.195 ms for the original rows and 28.271 ms
for the restored rows. These Windows x64 measurements are local samples.

The six-stream Windows x64 release check restored 284,929 slots
and the other five arrays in 5.432 ms. The median full storage sweep
took 29.983 ms on the original rows and 32.584 ms after restoration.
These measurements exclude server startup and subsequent SQLite work.
With the [packed map](../docs/PERFORMANCE.md#embedded-map-cost), the
`prepare_us` interval also includes restoring terrain and structure
directories. The timed storage searches still start after preparation.

## Interaction masks

The optional fourth argument requires the two address outputs. It stores one
byte for each of the 284,929 sorted slot rows followed by one byte per 17,122
sorted furniture sites. Update `crates/world/data/storage.bin`, `cartons.bin`,
`unstocked.bin`, `troughs.bin`, `racks.bin` and `reach.bin` from the same successful scan. Compare all six digests.
Changing a sort key without changing the length would shift the meaning of
the masks. The reference `reach.bin` has 302,051 bytes and SHA-256
`ad04c08cbddec200d033b5d98b0565881351a445726988c2cee6e6bbc0a4381c`.

Bits 0 through 7 indicate a blocked approach from NW, N, NE, W, E, SW, S
and SE respectively. A zero bit means no confirmed static wall. Standing on
the target square never crosses an edge. For each adjacent pair the scanner
checks the west face of the higher X and the north face of the higher Y.
For diagonal pairs both rows and columns contribute. It does this after
processing all cells to include neighbors across cell boundaries. No wall
coordinates or tile layers appear in the output.

The 214,471 distinct indexed squares include 167,687 with at least one
restriction, totaling 650,516 blocked directions. Every compartment on one
square shares a mask. [Runtime lookup](../crates/world/src/geometry.rs)
checks the target, then the reverse direction from the actor if only its
square is indexed. Neither endpoint being indexed leaves just the usual
distance and floor checks. Relocating a supported box changes which square
is checked. The box's own solidity contributes no edge.

`IsoWorld` assigns collision flags to `WallW`, `WallN` and `WallNW`.
The scanner accepts these only on a known floor without ambiguous layers.
A door, frame, window or climbable obstacle rules out a static verdict on
that square. A standalone cut, transparent wall or overlay anchor does
not prove an opaque wall. See the [client interaction checks](../docs/protocol/packets/game-134-RequestItemsForContainer.md#interaction-range).
This subset cannot decide general movement, stairs, closed doors or live
wall destruction. Its use for modified terrain is **UNVERIFIED**.

## Window candidates

The optional fifth output contains 19,838 unique ground-level pane
addresses. Each row has big-endian unsigned 16-bit X and Y in tiles
followed by a direction and landing byte. Rows are sorted by X then Y.
The 99,190-byte `windows.bin` has SHA-256
`4594530ff1abad6166d265dfcf11e62d92c2e1e8a4568dd82e0ccdd5396f3172`.

| Byte | Direction | Opposite square | Count |
| ---: | --- | --- | ---: |
| 1 | West | Clear | 9,534 |
| 2 | North | Clear | 9,628 |
| 5 | West | Bed | 377 |
| 6 | North | Bed | 299 |

The original 19,162 rows with clear landings are byte-identical after
the bed extension. Their SHA-256 is
`5df0e087725b4079b7e338876ae53d40bffd11bd140698290966b27e158ba6a3`.

The supported prefix has a floor, a single frame and a closed pane,
with no inserted objects before the pane at index 2. A matching attached
wall overlay or floor decoration need not consume an index. The glass
sprite must have the same orientation as the frame and a recognized
smashed offset. The scanner excludes protected and obstructed squares.
The [glass landing](../docs/protocol/packets/game-137-AddBrokenGlass.md#placement)
must be on the opposite side in the same file cell and distinct from
all storage slots, furniture sites and other landings.

Only a clear floor receives loose glass. Bit 2 marks a [timed pane
over a bed](../docs/protocol/packets/game-122-NetTimedAction.md#window-above-a-bed).
It requires a solid floor, exactly one bed carrying both `bed` and
`solidtrans`, and at most one east or south curtain. This excludes the
stairs exception to the free-square test. On the host side a single
non-diamond `FloorOverlay` marked `solidfloor` directly above the floor
can attach without changing object order, matching the west pane at
(10758, 10267, 0). That exception applies only to the bed case.
Only the pane is persisted and replayed there. An isolated 89 or 137
cannot bypass the timed request.

This intentionally excludes some valid windows. Random layout changes,
new barricades, other levels and the live loaded object index of each
candidate are **UNVERIFIED**.

## Two-sided pane lookup

The optional sixth output supplements `windows.bin` without changing
the original index or its existing references. Regenerate both files
together. The [runtime lookup](../crates/world/src/geometry.rs) named
`pane` resolves either index. The earlier `window_landing` and
`window_glass` functions retain their original scope.

The Build 42.23.0 `pane-sides.bin` contains 8,056 additional rows in
40,280 bytes, with SHA-256
`4e0632a0d45d7646e1249935681e47abf1c31c21894fe051e6a06adde7ce74bf`.
Together both files describe 27,894 panes. Each supplemental row starts
with the same big-endian X and Y in tiles. The last byte contains
independent flags. Bits 0–1 give west (1) or north (2). Bit 2 marks a
solid obstruction on the host. Bit 3 marks an obstruction on the opposite
square. Bit 4 indicates one separate rug before the frame, giving index
3 on 363 panes. Other panes use index 2. Higher bits are zero.

| Host | Opposite | Additional panes |
| --- | --- | ---: |
| Clear | Clear | 1,737 |
| Blocked | Clear | 5,511 |
| Clear | Blocked | 702 |
| Blocked | Blocked | 106 |

The [extra-actions client reports](../docs/protocol/packets/game-122-NetTimedAction.md#choosing-the-side-of-a-building-window)
for (10766, 10273, 0) select the west pane at index 3 and the
curtain at index 4. In the base map a separate floor rug consumes one
slot before the frame. The trim attaches to that frame. A dresser
after the curtain contributes `solidtrans` on the host. The opposite
square is clear. At (10774, 10275, 0) the west pane is at index 2,
with clear ground on the host and a bed on the opposite square.

For the index-3 prefix the first item above the floor must be a movable
`FloorRug` with `attachedFloor` and no overlay. A non-diamond
`FloorOverlay` attached to the floor does not count as a rug. Other
objects before the frame make the pane ambiguous. A recognized
obstruction requires a non-overlay furnishing with `solid` or
`solidtrans`, `IsMoveAble` and `BlocksPlacement`, or the existing
verified bed prefix. Unknown sprites, mixed stairs and obstructions,
special surfaces and protected windows do not qualify. Plain stairs
remain clear under the game's stairs exception.

The scanner excludes new endpoints that intersect either side of another
candidate, a storage address or a movable furniture site. The original
index has 14 squares where one host is another pane's opposite square.
Owners must resolve overlapping glass placement by tile across panes.

`IsoWindow.addBrokenGlass` chooses the square across the window from
the character. `IsoGridSquare.isFree(false)` tests the selected floor
independently of character occupancy. Either side can have a solid or
solid transparent object. The index classifies glass placement only.
It cannot establish the actor's current position, authorization, a
completed strike or a live change to an obstacle.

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
windows, trees, unsupported stack replacements and scripted entities.
Ordinary addressed containers with no loot profile use the policy above.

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

## Facade panes

The optional final output `facade-panes.bin` contains sorted 5-byte
records. A pair of big-endian u16 ground coordinates precedes a flag
byte. Its two low bits encode west (1) or north (2). Bit 2 distinguishes
a separate pane after a wall-mounted air conditioner at index 3 from
permanent shop glass at index 1. Only the separate pane may have a
direct curtain (bit 3), indoor host (bit 4) or indoor neighbor (bit 5).
Both endpoints must be clear and free of any conflicting pane, indexed
storage or movable furniture. Original indices retain priority.

The [road recording](../docs/protocol/packets/game-122-NetTimedAction.md#commercial-glass-and-wall-mounted-objects)
confirms the indices at two sites. A full-height shop window has the
same frame and pane direction, permanent lock, independent smashed and
glass-removed offsets, no opening and at most one attached floor
overlay. The separate pane requires a matching frame, wall trim and
non-solid wall-mounted conditioner followed by a closed operable
window, optionally followed by a matching curtain. Other stacked
objects are excluded.

The 1,550-byte output includes 144 permanent shopfronts and 166 ordinary
panes. Its SHA-256 is
`e9df3b662b813732e4acb317c4cee76792454731d4294f5860a55a2f1d175ac7`.
All eleven preceding outputs were reproduced byte for byte.
Across the three window address lists 20,829 panes have at least one
verified unobstructed indoor side. This count precedes runtime checks
for an active actor, saved damage and competing actions.

## Multilevel windows

Run `target/discover_map.exe --window-floors <media> crates/world/data target/window-floors.bin`
after preparing the base map indices. The mode reads all cell headers,
including room rectangles without a storage profile, and scans their
signed floor layers. The first nonzero storage profile still wins.
The previous three window lists retain all ground addresses. This
additional list includes only independent new host squares.

Each sorted eight-byte record has two big-endian u16 coordinates,
signed i8 Z, a byte object ordinal and a flag byte. Low bits 1 and 2
mean west and north. Bits 2 and 3 indicate an allowed stance on the host
and neighbor respectively. Bits 4 and 5 indicate room membership on
those sides. Bit 6 permits a normal opening. Bit 7 identifies a
verified curtain at the immediately following ordinal. The last byte
records a host and neighbor glass exclusion in bits 0 and 1 for
otherwise usable sides. Its upper six bits distinguish ordinary (0),
shattered (1), glass removed (2), protected (3), unsupported sprite
(4), mutable (5) and uncertain surface (6). Only ordinary and mutable
sites can grant actions. The complete sort key is XYZ
and ordinal, so a corner retains each of its panes.

`CellLoader` creates separate objects for an ordinary wall frame and a
pane. A wall overlay with a matching wall and a floor overlay on a
floor attach without a new ordinal. A separate floor covering or
wall-mounted object does count. A combined full window does not also
create a frame. In `CellLoader.treatWindowFrameAsOverlay` an ordinary
wall perpendicular to the window does not consume its frame, so both
objects count. A permanent lowercase window with a verified smash
offset creates a single pane whether freestanding or on a matched
frame. It never grants an opening. The loader reuses or replaces the
first diamond floor for a second opaque diamond floor, retaining one
floor object. The shared object-order resolver assigns ordinals to
independent objects, including mixed walls, neighboring storage and
multiple windows on one square. Ambiguous prefixes cannot identify
a window reliably. Both the actor's side
and the other side are checked at the same elevation. Without a floor
`IsoGridSquare.isFree(false)` cannot authorize an ordinary landing.
See [multilevel windows](../docs/protocol/packets/game-122-NetTimedAction.md#multilevel-windows).

Before resolving ordinals, `IsoWorld` indexes variant offsets within
each sprite sheet. `IsoSprite.getSprite` adds a signed displacement to
the numeric suffix. `CellLoader.DoTileObjectCreation` checks the removed
variant before the smashed variant and constructs the base window with
the corresponding damage. The open variant is not remapped by that
loader. Door, light switch and curtain constructors precede the lower
case window flags. A sprite name alone cannot identify its runtime type.
The `IsoWindow` constructor reads permanent locking and separate open
and smash offsets. `IsoWindow.isInvincible` consults the sprite and
same-axis objects at the host. Mutable sites occur only opposite the
window. They keep the static host and plain-floor stance, while a
strike toward the furniture must use its current stored revision and
collision. Eleven kinds have `solidtrans` and four do not. None has
`solid`. See [movable landings](../docs/protocol/packets/game-137-AddBrokenGlass.md#movable-furniture).

The Build 42.23.0 output has 76,641 additional addresses, comprising
137 below ground, 29,632 on the ground and 46,872 above. Its 613,128
bytes have SHA-256
`155c1562fcffd32dff4354fa04642a9565c22ccd2518d36d81720e7ebae273ce`.
Of these addresses, 12 below ground, 8,069 at ground level and 22,511
above ground have both an operable sprite and an interior stance.
Across the four address lists, 51,421 out of 104,845 indexed panes
satisfy those static first-opening conditions. A full ordinal census
is different from the number of reachable or operable windows.

The supplemental index contains 69,223 intact panes with at least one
direct stance. Of those, 238 have a movable landing opposite the host,
including 190 initially bare floors and 48 initially occupied floors.
These 238 admit 206 two-sided and 32 reverse-only approaches, with 204
possible first indoor openings. The other 7,418 placements comprise
5,886 with no verified direct approach, 378 shattered, 302 with glass
removed and 852 protected. Across the four lists, 65,517 panes admit
timed strikes from both sides and 31,910 from one side. Initial indoor
opening is possible from both sides of 195 panes and one side of 51,226.
The 96 squares hosting two panes each have at
most one operable window. Their impact records use distinct ordinals,
even if both face the same direction. Initial placement
in a procedurally generated basement and nonzero-floor behavior in a
live session remain **UNVERIFIED**.

## Indoor floors, lamps and road sites

Build the same scanner and give it an existing output directory outside
the client install. The three output files must be absent.

```powershell
New-Item -ItemType Directory -Path target/sites
target/discover_map.exe --sites $media target/sites
```

The offline [site pass](map_sites.rs) joins complete room rectangles to
the placement stream for all 4,065 cells. Cargo needs only the resulting
indexes under `crates/world/data`. The original sprites, layer stacks
and room names never appear in these files. All coordinates below are
big-endian. Z is one signed byte. X and Y take two bytes each.

| File | Rows | Contents | SHA-256 for 42.23.0 |
| --- | ---: | --- | --- |
| `indoor-runs.bin` | 152,120 | Z, Y, starting X, inclusive horizontal extent in one byte | `03c4264288b24808f81ada7e2e4bf74425fc45b124f5b8f699a97214524ed618` |
| `table-lamps.bin` | 4,016 | X, Y, Z, object index and one-byte lighting variant | `e267249cd40a1b592e1a75728ba033d45a81bb74982a54b5ffcd7e07e4a65b23` |
| `road-sites.bin` | 482 | X and Y of a ground-level road center | `6671ffdeb1c5f9d2bac5395c04a3047e3e8d9c438be8a3a416025f0f365935d0` |

The runs cover 1,805,382 supported indoor squares between levels −17
and 27, including all 276 earlier positive samples. The floor family
affects movement modifiers only. Independent lights require a checked
dresser support and a final movable lamp. The embedded catalog resolves
the colors of 24 variants on startup. Ground-level parking requires a
clear nine-by-four exterior rectangle with the inspected street base,
two bare middle strips and the supported shoulder overlays. See
[parking](../docs/VEHICLES.md#muldraugh-parking-space).

Cargo delta-encodes the indoor runs, doors, panels and supplemental
window addresses with the same codebooks used for storage. It decodes
and compares each stream byte for byte before embedding it. The startup
worker restores all six immutable indexes together before admission.
The server never scans a client, map pack or game installation.
