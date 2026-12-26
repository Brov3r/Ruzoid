# Static base-map census

[Build 42.23.0](../docs/protocol/VERSION.md) is the evidence target.
This optional developer check reads a matching, unmodified client.
It never starts the game. Normal builds, CI and a running Ruzoid process
use only the compact repository indices.

## Reproduce the report

Run from the repository root, using an existing local client path for
`$media`. The output is tab-separated. Omit `--by-cell` for aggregate rows.

```powershell
$media = 'C:\Program Files (x86)\Steam\steamapps\common\ProjectZomboid\media'
New-Item -ItemType Directory -Force target | Out-Null
rustc --edition 2024 -O tools/discover_map.rs -o target/discover_map.exe
& target/discover_map.exe --audit $media crates/world/data --by-cell > target/map-audit.tsv
if ($LASTEXITCODE -ne 0) { throw 'Map verification failed. Discard the partial report.' }
rustc --edition 2024 --test tools/discover_map.rs -o target/test-map.exe
& target/test-map.exe
```

The [independent pass](map_audit.rs) enumerates all header and pack
origins, compares their union and membership against every bit of
`cells.bin`, and checks the map's fixed tile scale. It bounds every
individual chunk stream by the following offset or EOF, including
entirely empty streams. The header dictionary binds local names to the
seven tile-definition inputs, including the late property patch. Only
the bounded binary cursor and property hints are shared with the
[discovery tool](map-discovery.md). The denominator derives directly
from placed layers and never depends on which objects passed discovery.

The audit projects square-local order independently of the shared
discovery resolver. In `IsoCell`, names missing from the initialized
sprite dictionary are skipped. `CellLoader.DoTileObjectCreation`
distinguishes a special constructor from an attachment. A wall overlay
without a target creates its own object, while a floor overlay never
consumes a slot. A window frame on an existing matching wall is an
attachment unless a combined glass sprite is placed. A subsequent
priority wall moves ahead of the last existing door. Updating the
sprite of a stacked container in `IsoGridSquare.FixStackableObjects`
does not delete the compartment. The audit checks the resulting
ordinal and the original family and role of each panel, including
its open state and garage interior-side marker.
For expanded single-door controls, the upper bits must agree with the
leaf's own strength and climbability. They cannot overlap an original
control, a forced lock or a solid or tree on the projected host.
The report keeps the original control counts separate.

The optional `double-controls.bin` cross-check expands each root into
eight disjoint squares, including the two unoccupied center positions.
The independent order projection must find just one floor on the inward
row, and a floor followed by the declared panel at ordinal 1 on the
closed row. It checks the axis, individual member, fence strength, forced
locks, static obstacles and room membership of both moving destinations.
An absent or overlapping footprint fails the audit.

The `cell`, `level` and `all` rows use the column names on the first line.
`cx` and `cy` count 256-tile source cells and `z` is a signed floor.
`positions` counts nonempty square stacks. `layers` counts individual
placed sprites, including attachments. Every declared floor receives a
row even if all of its chunks are empty. `metric` reports global counts.
`leaves` and `primary_type` rows contain a family or anonymous ordinal,
its placement count and the matched count. Anonymous ordinals follow
the first occurrence of each primary container value in this build's
definition order. A `miss` row records the first applicable diagnostic
for a placement without a retained address. These categories are
exclusive. They help prioritize inspection when several conditions
apply on one square.

The index comparison consumes one key per exact X, Y, Z, object index,
family and compartment, plus direction where available. Decorative
attachments and floor replacements do not add an object ordinal. The
door projection accounts for later priority walls. The inclusive
`map-doors.bin` must reproduce every legacy address with its original
control direction. The supplemental `window-floors.bin` augments the
three ground lists. Both newer inputs are optional to allow comparison
with earlier snapshots. An unmatched stored row, conflicting identity
or inconsistent legacy control fails the audit.

## What is counted

- One primary compartment and one extra freezer slot where declared.
  `IsoObject.createContainersFromSpriteProperties` excludes fruit bushes
  and corn. The report lists those placements separately. A declaration
  can still require a special constructor, a master object, an overlay
  decision or a runtime check. This denominator is an upper bound on
  usable fixed storage.
- `slots` retains **all** primary and freezer declarations, including
  feeding troughs. `indexed_slots` counts only inventory addresses.
  `troughs` and `indexed_troughs` describe the passive declarations and
  their exact addresses in `troughs.bin`. The latter grant no inventory,
  feeding or other gameplay action. `recognized_slots` is the sum of the
  two disjoint matched counts. The audit derives the last grid position
  from sheet, facing, group, custom name and grid coordinates. It checks
  the two displacement bytes against a unique master on the same floor
  following `IsoFeedingTrough` construction. Missing masters and ordinary
  sprites without that constructor must use distinct sentinel pairs.
  No constructor or master is inferred from proximity alone.
- Each door leaf appears once. `IsoWorld.setOpenDoorProperties` also
  gives an open member of a single-door pair its closed member's axis.
  Multipart declarations count individual panels. Ordinary and special
  single leaves are disjoint. The latter include fences, hoppable
  variants and forced locks. Open members cut across both groups.
- Lowercase window declarations identify glass. Uppercase frame hints
  alone never add a pane. The alternative smashed and glass-removed
  offsets follow `IsoWorld.loadedTileDefinitions` and
  `CellLoader.DoTileObjectCreation`.
- `interior_windows` counts panes with at least one unobstructed indoor
  side and a verified opening. `window_controls` counts explicit control
  layouts, which can overlap that group. `shared_window_sites` counts
  window hosts or opposite endpoints also named as storage or furniture
  squares. A shared location alone does not mean an object index collision.
  State 5 needs a confirmed movable site across the pane, a stationary
  host and a standable opposite tile. Its clearance remains subject to a
  live check. A protected or damaged pane receives no operational flags.

## Results for Build 42.23.0

The independent projection found an address for every declaration in
the three families, with zero unmatched index entries. Each table row
covers an entire signed floor range. The two container columns add up
to the raw compartment count, including passive troughs. Door and pane
counts include every panel or pane at its individual object ordinal.

| Floor range | Cell floors | Inventory slots | Passive troughs | All slots | Door leaves | Glass panes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Below ground | 110 | 2,811 | 0 | 2,811 | 755 | 137 |
| Ground | 4,065 | 196,207 | 2,873 | 199,080 | 61,115 | 57,836 |
| Above ground | 3,074 | 85,911 | 1 | 85,912 | 28,985 | 46,872 |
| **Total** | **7,249** | **284,929** | **2,874** | **287,803** | **90,855** | **104,845** |
| **Address coverage** | | | | **100%** | **100%** | **100%** |

Before the shared order pass the repository held 266,875 inventory
keys, 77,937 single leaves and 81,805 panes. The new pass accounts
for 56,886 additional declarations across the three families. This
includes 18,054 additional inventory slots, 2,874 passive troughs,
12,918 door panels and 23,040 panes. All original addresses remain
present. One previously conflated storage parent has a corrected
[capacity and policy](map-discovery.md). The census
separately identified 1,281,610 suppressed crop placements and 7,112
mixed-family squares. Of the inventory slots, 64,670 have their initial
loot disabled by the explicit unstocked mask. Of the 2,874 passive
declarations, 2,223 occupy a master position, 231 have a matching
master at their grid offset, four lack one, and 416 do not declare
the dedicated constructor. These addresses grant no automatic inventory.

The [single-leaf index](map-discovery.md#single-doors-across-floors)
includes all 74,407 ordinary and 3,530 special single leaves. The 207
open placements belong to these groups. Of 73,199 original static
controls, 72,966 have an indoor side and 101 more start open. A further
1,106 ordinary leaves, 43 gates and 1,862 climbable gates satisfy the
supplemental rules. The [panel index](map-discovery.md#multipart-door-panels)
adds 9,629 garage sections and 3,289 double-door members. The complete
assembly and movement requirements are stricter than address coverage.
Together the 76,078 single controls, 9,545 sections in 2,898 complete
garages and 1,344 sections in 336 reversible double doors account for
86,967 sections with an initial control path. The other 3,888 include
1,859 singles with unresolved locks or obstructions, 84 garage parts
without a consistent complete chain and 1,945 double-door members
without a verified reversible sweep. One accepted command acts on a
whole assembly. The count uses individual parts.

Of 104,845 panes, 680 have an initial broken-glass or glass-removed
variant. The report counts 43,734 control markers and 51,421 verified
indoor opening candidates across the overlapping control layouts.
These figures precede mutable collision, access and lock checks.
For 12,301 panes at least one endpoint shares a square with storage
or movable furniture. All indexed objects retain distinct ordinals
or independently declared compartment identifiers.

For a new client version, verify the build and source formats first.
Rebuild all candidate indices in a separate directory and audit that
directory before replacing any shipped file. Compare the exact retained
keys and controls across snapshots. Investigate every removed or moved
identity before reusing saved state.

## Map boundaries

The default world uses `Muldraugh, KY` headers and lot packs. The other
starting-town folders supply spawn or selection metadata. Challenge
maps are separate worlds. Chunk initialization metadata, world-map
polygons, roads and annotations, spawn scripts, room tones, regions,
zones and procedural basement configuration do not add independent
static tile layers to this source. Treating them as duplicate sources
would count a placement more than once. Client textures, artwork,
scripts, localized text and raw map files stay out of all outputs.

The default world has 4,065 complete header/pack pairs, 4,162,560
chunks and 7,249 cell-floor rows from Z –17 to 29. These contain
258,842,036 populated positions and 470,852,184 layer references.
`IsoWorld.registerFakeJumboTree` accounts for 4,574,504 placements
without a file-backed sprite declaration. Of the 68 still unresolved,
44 concern billboard signs, 13 wall graffiti, 7 damaged fencing and
4 exterior roof variants. Their constructor behavior is **UNVERIFIED**.
A known declaration at the same square is still counted.

Static addresses do not establish randomized locks, generated loot,
vehicle occupancy, player edits or a successful network action.
Procedural basements, dynamic placements, additions from mods and
other worlds are outside this census. Actual in-game operation of every
listed address is **UNVERIFIED**.
