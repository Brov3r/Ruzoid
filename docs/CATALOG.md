# Built-in game catalog

A checkout supplies [normalized records](../crates/server/catalog.tsv) for
[Build 42.23.0](protocol/VERSION.md), Steam client 27379912. The
[Cargo build script](../crates/server/build/catalog.rs) creates SQLite in
memory, checks keys and group counts, adds the indexes and compresses the
image into the executable. It runs on Windows and Linux builds. No installed
game, dedicated server, Java runtime, Python interpreter or download of game
content is required for normal builds, tests or deployment.

## Inspect a standalone binary

Run these commands from PowerShell. On Linux use `./Ruzoid`.

```powershell
.\Ruzoid.exe --catalog
.\Ruzoid.exe --catalog item Base.Axe
.\Ruzoid.exe --catalog item '#43'
.\Ruzoid.exe --catalog tile fixtures_windows_01_0
.\Ruzoid.exe --catalog skill Woodwork
.\Ruzoid.exe --catalog character_profession base:burglar
.\Ruzoid.exe --catalog character_trait base:brave
.\Ruzoid.exe --catalog vehicle CarNormal
.\Ruzoid.exe --catalog animation_node zombie/idle/defaultIdle
.\Ruzoid.exe --catalog action_state player/idle
.\Ruzoid.exe --catalog tile_reference
.\Ruzoid.exe --catalog build 42.23.0
```

With no group, the command prints each stored group and its count. A group
lists local numbers and exact, case-sensitive keys. An additional selector
returns a row with JSON properties. Quote numeric selectors in shells where
`#` starts a comment. A missing record exits unsuccessfully. The `skill`
filter selects playable skill names from the `perk` registry.

The [reader](../crates/server/src/catalog.rs) compares the cache byte for byte
with the compressed image as it inflates. On first use or damage it writes
a temporary image beside the executable, synchronizes it and renames it to
`data/catalog-<build>-<crc32>.sqlite3`. It opens that database read-only and
checks the target and all 55 existing item assignments before opening a world.
The checksum distinguishes different caches. The byte comparison checks
their actual contents. New versions can leave old caches in place. The
inspection command never initializes settings, player storage or UDP.

## Coverage and limits

The snapshot contains **92,399 records in 99 groups**, including diagnostic
references. The build manifest is separate. Entries represent identifiers
and selected factual attributes. A definition alone cannot authorize an item
transfer, select an editor trait, place an object or run an animation.

| Group | Covered in 42.23.0 | Evidence and limits |
| --- | --- | --- |
| Items | 5,093 distinct full names from 5,106 declarations | Base script order with template files first and 13 overrides. Includes declared numeric and boolean fields, type, tags, clothing and selected references. Absent properties stay absent. |
| World objects | 219 entities, 46 erosion names, 210 sprite configurations and 8 overlay configurations | Component tile links and candidate versions follow the [RequestData notes](protocol/packets/game-043-RequestData.md#sprite-versions-required-by-the-client). Erosion categories supply unique object names. Street cracks register the grass object. |
| Tiles | 60,779 names with numeric IDs | 61,276 declarations across six layers, 498 replacements retaining the first ID and one generated tree. A separate patch has 11,728 existing targets and 304 absent targets. The latter allocate no IDs. |
| Characters | 47 perk slots including 35 skills, 7 categories, 3 inactive slots and 2 sentinels | Uses PerkFactory declaration slots, parent categories, passive flags and per-level XP after the multiplier. Also includes 97 traits, 25 professions, costs, conflicts, boosts, grants, 24 character stats, 17 body parts and 26 moodles. |
| Appearance and animals | 239 male and 170 female outfit keys, 1,795 clothing keys, 91 hair styles, 9 beards, 8 voices, 30 animal and 21 breed keys | XML names and explicit shared definition identifiers. Outfit gender and breed family are part of the lookup scope. |
| Vehicles | 241 scripts including trailers and damaged variants, 55 zone names | Scalar fields, template references, parts, wheels, seats, attachments and areas. The existing `part` and `passenger` arrays preserve [declaration order](#vehicle-declaration-order). |
| Animation | 2,236 clip paths, 400 legacy paths, 28 sets, 493 state keys and 2,965 node files | Keys are relative paths without extensions. Four XML files sit outside state directories. Node fields link names, clip references, event names and target names. The 28 action groups have 485 state directories. Links omit conditions, timing and executable behavior. |
| Other registries | 965 craft recipes, 63 evolved recipes, 29 repairs, 61 fluids, 464 item tags and more | Script headers and registered resource keys include sound, model and print identifiers. Only selected metadata is retained. Recipe execution, localization and asset payloads are outside the catalog. |

The tile reader follows `IsoWorld` load order and `IsoSpriteManager` duplicate
handling. Properties are the merged declarations, including empty-string
flags. Open, smashed and glass-removed links resolve by sheet-relative
offset. This is separate from the world dictionary's sprite register.

### Vehicle declaration order

The 241 vehicle definitions contain 7,990 explicit part memberships
and 380 passenger places. Both arrays retain their own first-declaration
order in the model and in each of the 69 vehicle templates. The global
`vehicle_part` and `vehicle_passenger` groups remain name dictionaries
with 56 and 6 keys. Wheels, areas and attachments keep their sorted
catalog representation.

The extractor follows `ScriptParser.Block.elements`, `VehicleScript.Load`,
`LoadTemplate`, `LoadPart`, `LoadPassenger` and the part and passenger
copy methods. Direct declarations, inline `template!` bodies and copied
`template` members take effect where encountered. An exact selector
copies an existing name. A whole-list selector copies the source order.
Redefining or copying an existing name updates that slot in place.
Wildcard child patterns modify existing components without creating a
new name. The catalog retains names only, so it does not reconstruct
these property changes.

For example, `CarNormal` starts with `TrunkDoor`, `TruckBed`, then the
two front and two rear seats. In `VanSeats` the rear passenger pair
precedes the middle pair. Alphabetical sorting would change both layouts.

`VehicleParts.setScript` rebuilds its collection in script order and can
reuse existing parts by name. Runtime assembly can also create a part
that has no explicit part declaration. A populated lightbar block on
`PickUpTruckLightsAirport` and `PickUpTruckLightsAirportSecurity`
introduces `lightbar` before the 34 declared parts in each model.
The catalog deliberately preserves only the 34 explicit names in
those two arrays. **UNVERIFIED** — correspondence between declaration
positions and wire indices, saved instances and runtime modifications.

### Texture and clip audit

The audit scanned 4,065 Muldraugh cell header dictionaries and matched
25,891 distinct tile names to numbered definitions. Every remaining
name is present in the PZPK v1 directory of `Tiles2x.pack`. The scanner
uses the page directory format in `TexturePackDevice` and skips image
bytes. These 154 `tile_reference` entries carry `texture_only` and no ID.

| Origin | Names | Evidence |
| --- | ---: | --- |
| Map headers | 66 | 44 `signs_billboards`, 12 `overlay_graffiti_wall_02`, 6 `fencing_damaged_01b` and 4 `walls_exterior_roofs_30_21`. Scanning the nine affected LOTP files confirmed 68 placements. Only counts are stored. |
| Entity overlays | 88 | `crafted_skins_drying_01` names participate in overlay versions. They stay in their original order in the version input. |

`IsoCell` looks up the named sprite when creating a lot object. If absent
it reports a missing definition and skips creation. A texture key alone
does not establish collision, placement or an ID. Runtime additions to the
named sprite map are **UNVERIFIED**.

The refresh checks exact animation names in X animation sets, embedded
X and GLB mesh metadata and runtime animation declarations. It applies the
name after the first `|` as in `ImportedSkeleton`. `AnimationSet.Load`
discovers state directories and `AnimState.Parse` scans their XML files.
`AnimationPlayer.play` uses the exact string key for ordinary clips. If
absent it warns and returns no track. `clip_reference` records the affected
nodes and the result of the static check.

| Name | Finding |
| --- | --- |
| `AnAnim` | The three references are in root-level player XML outside state directories. The fourth root-level file is `grappleGrab.xml`. |
| `Bed`, `Bob_LureLow`, `Bob_SprintToStop_2h_Heavy`, `DeerFawn_IdleEating01` | No exact declaration for the bed, lure, sprint transition and fawn nodes. |
| `Bob_SneakToSneakRun2H_Heavy` | The matching filename declares `Bob_SneakToSneakRun2H_heavy` with a lowercase h. |
| `Zombie_CrawlLunge_Defended` | The matching filename declares `Zombie_CrawlLunge_Defend`. |

The previous filename-only audit caught the first five keys. The two
additional discrepancies leave six references inside state directories
without exact declarations. No alias, replacement clip or game asset is
shipped. Whether those branches are reached in live play is **UNVERIFIED**.

**UNVERIFIED** includes runtime-only registrations, effective engine
defaults and post-processing, full animation binding, loaded sprite hashes,
all variant behaviors and general map placement beyond the targeted audit.
The catalog has no map geometry, rendered assets, audio, scripts or Java
code. The [editor](../crates/server/src/registry/editor.rs) consumes its
profession and trait rules during profile creation and recovery. The table
alone does not implement movement, crafting, vehicle simulation or zombie AI.

## Data contract

Each source row holds four tab-separated fields in UTF-8. These are the
group, key, optional decimal number and a JSON object. The first row
contains the target, client build ID, per-group counts, audit and SHA-256
of the following rows with LF line endings. The table `catalog` exposes
`kind`, `name`, `id` and `properties`. The primary key is `(kind,name)`.
A partial unique index covers `(kind,id)` and a second preserves the shared
world ID space. `counts` and `skills` are read-only views.

```sql
SELECT id, name, properties->>'Weight' AS weight
FROM catalog WHERE kind='item' AND properties->>'ItemType'='base:weapon';

SELECT name, properties->>'parent' AS category
FROM skills ORDER BY id;

SELECT name, properties->>'OpenTile' AS open_sprite
FROM catalog WHERE kind='tile' AND id=16384;
```

Item and entity IDs belong to Ruzoid. The first 55 retain the existing
[wardrobe and household order](../crates/server/src/wardrobe.rs). New names
append after the highest reserved ID. Removed names keep their ID as
`retired_item` or `retired_entity`. A return restores the same ID. Tile
IDs and perk slots come from the target version and have separate scopes.
Many groups are keyed only by name. Do not assign wire meaning to row order.

[Bootstrap](../crates/server/src/bootstrap.rs) advertises all 5,093 items
and 219 entities in the [world dictionary](protocol/packets/game-043-RequestData.md#independent-server-definitions).
The [registry loader](../crates/server/src/registry.rs) verifies contiguous
ID ranges and all five counts. Registration does not broaden the editor,
loot or persistence allowlists. The server stores the exact transmitted
dictionary in `world_dictionary` before accepting connections. It rejects
changed bindings, retired names or interleaved ID ranges until an explicit
migration and matching protocol support exist. Run database queries outside
the tick and network tasks. Local inspection dispatches no player decision.

## Updating a game version

Contributors can build and inspect the current snapshot from a clean
checkout. These additional offline checks require only Python 3.10+.

```powershell
python -B tools/catalog.py
python -B -m unittest discover -s tools/tests -p "test_catalog.py"
```

For a new target one maintainer needs a licensed, unmodified Steam
**client** and a matching read-only client reference. Use an authorized
source for the new identifiers. A checkout cannot deduce a future build.
The [refresh tool](../tools/catalog.py) reads the client manifest, selected
declarations, names and map header dictionaries. It does not start either
program, read server resources or execute Lua.

1. Establish the new version and client Steam build independently. Update
   [the compatibility target](protocol/VERSION.md) and protocol version
   together. Keep the existing snapshot as the append-only ID ledger.
2. Run the comparison below. A mismatch returns a nonzero exit code.
   Review the per-group additions, removals and changed records. Check
   changed formats, counts, IDs, new categories and unresolved links.
   A changed client may require extending the extractor and its evidence.
3. Refresh on a working branch. Read the resulting diff, rerun the comparison
   and verify the snapshot and all tests. The tool validates the candidate
   before replacing the snapshot. If Windows denies replacement but allows
   writing, it retains the candidate until the written bytes match.
4. Review the [distribution constraints](AUTONOMY.md#rights-and-size)
   before making a snapshot, repository or binary public. Technical
   normalization alone establishes no redistribution rights.

```powershell
$client = 'C:\Program Files (x86)\Steam\steamapps\common\ProjectZomboid'
python -B tools/catalog.py --client $client --reference .decompiled
python -B tools/catalog.py --client $client --reference .decompiled --write
python -B tools/catalog.py --client $client --reference .decompiled
```
