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

## Results for Build 42.23.0

Each pair is the number of matched index rows over the raw placement
count. The [door index](map-discovery.md#single-doors-across-floors)
includes all 74,407 ordinary and 3,530 special single leaves. The 207
open placements belong to these groups. All 12,918 omitted door
panels have multipart declarations.

| Floor range | Source cell floors | Container slots | Door leaves | Glass panes |
| --- | ---: | ---: | ---: | ---: |
| Below ground | 110 | 2,680 / 2,811 | 728 / 755 | 120 / 137 |
| Ground | 4,065 | 183,159 / 199,080 | 48,286 / 61,115 | 48,759 / 57,836 |
| Above ground | 3,074 | 81,036 / 85,912 | 28,923 / 28,985 | 32,926 / 46,872 |
| **Total** | **7,249** | **266,875 / 287,803** | **77,937 / 90,855** | **81,805 / 104,845** |
| **Matched** | | **92.73%** | **85.78%** | **78.02%** |

The earlier snapshot contained 220,260 slots, 24,410 ordinary doors and
28,204 panes. The expanded index preserves those addresses. The census
found no unmatched index entries. It separately identified 1,281,610
suppressed crop placements and 7,112 mixed-family squares. Of the retained
slots, 46,615 have no automatic loot policy. Ground and supplemental
panes together have 40,884 verified clear interior opening sites. Of
the ordinary door addresses, 73,199 pass the static control gate and
72,966 of those have at least one interior side. An additional 101
unobstructed doors start open without a verified interior. These
control counts precede the live world's checks.

The following diagnostic counts sum to the missing declaration totals.
A group is a useful first inspection point. It does not assert that a
particular feature is the only blocker.

| Storage diagnostic | Slots | Window diagnostic | Panes |
| --- | ---: | --- | ---: |
| Shared opening | 7,567 | State or offset | 8,065 |
| Special constructor | 5,573 | Floor configuration | 7,261 |
| Unsupported profile | 3,533 | Remaining stack or landing | 2,800 |
| Unresolved overlay | 2,724 | Obstruction or special surface | 1,413 |
| Floor configuration | 757 | Shared storage | 1,339 |
| Special layer | 329 | Damaged variant | 680 |
| Replacement stack | 319 | Commercial stack | 556 |
| Other | 79 | Long object prefix | 516 |
| Decoration | 45 | Frame | 318 |
| Unknown layer | 2 | Shared opening | 80 |
| | | Source cell edge | 12 |
| **Total** | **20,928** | **Total** | **23,040** |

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
