# Autonomous Build 42 world

This plan targets [42.23.0](protocol/VERSION.md). The first stage provides
a [built-in reference catalog](CATALOG.md). The current target is a
persistent neighborhood where stock clients can take an item, change an
obstacle, treat an injury and return after a restart. Administration,
zombies and animals are separate workstreams. The current live check uses
one client. All multi-client acceptance tests below are deferred.

## Independence and deployment

**Distribute one executable** per platform, `Ruzoid.exe` or `Ruzoid`.
Data preparation, builds, automated tests, deployment and recovery require
no official server install, process, saves, generated dictionary, media,
JVM, game libraries or proxy. Ruzoid owns gameplay in Rust. An optional
separate loopback session can supply protocol observations for development.
Only reviewed, sanitized examples may become test inputs.

1. **Prepare a version.** A maintainer compares a licensed client and its
   matching read-only reference against the versioned snapshot. Review the
   diff and unresolved keys before adopting a new baseline. Never include
   the source installation or raw reference in a build.
2. **Build from a checkout.** Cargo validates and compresses the SQLite
   catalog and map indexes from the repository. Development and CI need
   no installed game, external data download, Python step or JVM.
3. **Run anywhere.** Copy the executable to a writable directory. Startup
   unpacks a disposable database beside the binary. The host needs no
   game, content import or manual cache setup. Back up mutable saves
   separately. A [disposable map cache](SERVER.md#standalone-startup)
   accelerates subsequent starts.

Names and indices identify types. Gameplay also needs placement, collision,
rules and state transitions. Never rely on joining players to supply
authoritative metadata.

### Rights and size

The [Project Zomboid terms](https://projectzomboid.com/blog/support/terms-conditions/)
§§2–4 and [modding policy](https://projectzomboid.com/blog/modding-policy/)
§§1–3 set conditions for tools, content, access and commercial use.
Keep the project unofficial, preserve legitimate client access controls
and require a purchased game. Retain the game's ownership distinction
in the [project notice](../README.md).
No blanket permission for this particular implementation or for publishing
an extracted database is assumed. Seek written clarification from The
Indie Stone before distributing derived catalogs or maps, including
compressed ones. Review the existing embedded map indexes, starter keys,
authentication model and any attribution requirements before distribution.
The development snapshot is in the repository. No binary release is implied.
Keep client sources, scripts, artwork and third-party binaries out of Git.

Measure executable, archive, generated database, cold start, peak memory
and tick cost separately. On Windows x64 the pre-change release build at
`d0674ac` was 7,117,312 bytes. The local 0.1.0 build with the icon,
metadata and license measured 7,268,864 bytes, or 3,412,796 bytes in
the single-executable ZIP. With the [catalog](CATALOG.md), the Windows
x64 release including dictionary binding measured 9,214,464 bytes and the
ZIP measured 5,172,518 bytes. The embedded database archive accounted for
1,727,631 bytes and produced a 13,664,256-byte cache. An independent offline
build reopened the same world with the identical dictionary. These are
local measurements for 42.23.0.

The later build with [game message routing](protocol/REGISTRY.md#runtime-routing)
and the standalone object indexes measured 10,534,912 bytes on Windows x64.
Its single-file ZIP measured 6,046,525 bytes. The embedded catalog
archive measured 1,727,506 bytes
and expands to a 13,672,448-byte cache. The [isolated check](protocol/SOLO.md#standalone-package)
passed using a fresh install and a disposable copy of the active save.

A local size experiment on the two
[embedded indexes](../tools/map-discovery.md) gave the following results.

| Bytes | Original | zlib level 9 | Coordinate deltas then zlib level 9 |
| --- | ---: | ---: | ---: |
| Storage | 1,982,340 | 756,845 | 384,590 |
| Furniture sites | 102,732 | 47,610 | 19,855 |
| Total | 2,085,072 | 804,455 | 404,445 |

The experiment encoded differences between consecutive unsigned big-endian
five-byte coordinate keys as unsigned base-128 integers, retaining remaining
fields, and compressed each stream separately. Both decoded streams matched
the original bytes exactly. The experiment covers only these two tables.

The earlier Windows x64 release build with [physical movement](COLLISION.md)
measured 32,198,144 bytes. A local ZIP size check with only `Ruzoid.exe`
and DEFLATE level 9 produced 21,405,518 bytes and round-tripped exactly.
With [persistent construction](CONSTRUCTION.md) the offline Windows x64
release build at `adccc2c` measured 45,752,832 bytes. Both map indexes
occurred once in their original form. A one-entry ZIP with DEFLATE level 9
measured 32,335,282 bytes and reproduced the executable byte for byte.

The [world build script](../crates/world/build.rs) now writes two XZ
streams using LZMA2 preset 6. Cargo checks the complete decoded bytes
against the scanner outputs before embedding them. Only the build host
needs the encoder. The build also records the SHA-256 digest of each raw
directory inside the executable. The [cache reader](../crates/world/src/geometry/embedded.rs)
accepts only both directories in order with the exact lengths and digests.
On a miss the [XZ reader](../crates/world/src/geometry/packed.rs) checks
CRC64, length and format before the [server](../crates/server/src/map_cache.rs)
publishes a replacement. No runtime import is required.

| Index | Scanner bytes | Embedded bytes |
| --- | ---: | ---: |
| [Terrain masks](../tools/map-collision.md) | 21,337,031 | 12,904,584 |
| [Structure counts and walls](../tools/map-structures.md) | 13,404,880 | 10,110,608 |
| Total | 34,741,911 | 23,015,192 |

With full LTO and speed optimization the Windows x64 release executable
measured 33,510,400 bytes before adding the cache. With cache support it
measured 33,522,176 bytes (31.97 MiB), down 26.73% from `adccc2c` before
archiving. Independent decoding from the executable reproduced both
scanner files and the 13,672,448-byte catalog exactly. Running `--catalog`
from an otherwise empty directory restored the same 99 groups and 92,399
records. The [map measurements](PERFORMANCE.md#embedded-map-cost) cover
startup time, memory use, warm reads and simulation ticks.

Keep mutable saves out of cache replacement. Never rewrite the binary
or unpack executable code.

The [implemented storage and furniture encoding](../tools/map-discovery.md)
uses 475,785 and 33,512 bytes respectively. Cargo verifies a byte-exact
round trip. Startup expands both in memory before Tokio. The combined
509,297 bytes save 1,575,775 bytes before executable packaging. This
measurement excludes the new geometry and window indexes.

## Current implementation

| Area | Verified in the tree | Missing capability |
| --- | --- | --- |
| Catalog | [99 groups](CATALOG.md), 92,399 records, 5,312 shared item and entity IDs. [Stock client](protocol/SOLO.md) accepted all 120 parts during creation and restore. | Six absent animation declarations, effective defaults and individual runtime script compatibility. |
| Sessions | [RakNet](../crates/net/src/lib.rs), admission, profile creation and restore, four spawn regions, nearby players, chat and some services. [Previous stock runs](protocol/VERSION.md) cover no-Steam entry and selected interactions. | Sustained multiplayer, many gameplay actions, Steam and additional local players remain **UNVERIFIED**. |
| Ownership | [50 ms tick](../crates/server/src/udp/game.rs), bounded queues, session generations, [movement budgets](../crates/world/src/simulation.rs), visibility, [events](EVENTS.md) and a SQLite worker. | [Swept movement](COLLISION.md) checks support, edges and committed objects. Live reconciliation, path planning and zombie simulation remain open. |
| Items | [Loot](INVENTORY.md) can issue 597 types, including 543 additional simple records. `Moveable` is separate. Seven one-input recipes include tearing supported cotton. A held root can be dropped on the current square. Short item reports are checked against 543 simple supply definitions. The original 55 keys retain their numbers. Selected clocks, held lights and loose placements have saved state. | Food, weapons, fluids, components, repairs, most recipes and general batch operations. Fridges stay empty. |
| Character | Creation validates 25 professions, 97 traits and 35 skills. Body, XP, carry limit and initial grants survive restoration. The timed pane path persists an injury. Applying and removing a clean rag updates the inventory and injury together. Private snapshots refresh health, stats, effects, XP and damage. Saved craft history covers seven recipes. Injury motion requires a supported gait on one of 1,805,382 indexed interior floor squares. Barefoot glass injuries require a matching step onto a saved landing. | General combat, death, needs, ongoing blood loss, healing and treatment of other survivors. |
| Vehicles | [One autonomous CarNormal](VEHICLES.md#operating-sedan), 41 component slots, doors, four seats, ignition, bounded driver updates, passenger positions, lights, horn, heater, six cargo slots, audio and persisted pose and charge. Four saved wreck profiles support private collision authority corrections. | Verify cargo display, signal feedback and remote interpolation with the real client. [Ground collision](VEHICLES.md#ground-collision-checks) has server tests. Driver reconciliation, trailer links, mechanical damage, engine failure and fuel simulation remain open. |
| Environment and community | Active world time persists, including idle checkpoints with a connected player. Dry conditions vary with seed and date. Faction membership, renaming, owner transfers and dissolution are durable. Whisper and faction grants expire when their owners leave. Sessions have speech colors and faction flags. The weather station reports temperature and humidity hourly. Registered stationary battery radios run on active game minutes. Faction positions are opt-in. Accepted pairs can settle eligible root items with an [atomic journal](SERVER.md#trade-history). | Storms, farming, utilities, wider trade, territory, radio and two-client verification. |
| Persistence | [SQLite](SERVER.md#sqlite-layout) holds world identity, a dictionary binding, version-253 characters, floor drops, stationary storage and other services. [Cartons](CARTONS.md) store sparse furniture revisions. [Transfers](INVENTORY.md) can atomically move owned item trees. | Cross-version migrations, global editable terrain, exploration history and persistent zombie population remain outstanding. Account schema version 3 and save version 253 have different meanings. |
| Map | The [scanner](../tools/map-discovery.md) uses [shared object order](../tools/map-order.md) across 4,065 cells. The [independent census](../tools/map-audit.md#results-for-build-42230) reconciles 284,929 inventory slots, 2,874 passive troughs, 104,845 panes and 90,855 door sections. The server indexes 4,775 movable objects, 12,347 furniture destinations, 518 plants, 71 refrigerator overlays and 4,016 table lamps. | An embedded [terrain index](../tools/map-collision.md) supports walking and physical access. [Persistent construction](CONSTRUCTION.md) covers plain wall demolition, wooden frames, wall upgrades and sided plank barricades. Multipart edits, procedural basements and general chunk reconstruction remain incomplete. |
| Map interactions | Static checks allow a strike on 97,427 panes and a first indoor opening on 51,421. Impacts account for movable furniture and the side of approach. [Door state](protocol/packets/game-197-SyncIsoObject.md#indexed-garage-groups) supports 76,078 single leaves, 2,898 complete garages and 336 reversible double doors. A group has one revision across all sections. | Live operation throughout the map is **UNVERIFIED**. Explicit saved locks and runtime obstructions take precedence. Incomplete groups, unavailable approaches, unsupported key state and uncertain panel movement remain restricted. |
| Zombies | [Loading](../crates/protocol/src/loading.rs) prepares 500 outfit seeds and an empty reanimated-player list. Four zombie-related IDs in the group below have captured tests. | No live zombie path. [World noise](protocol/packets/game-180-WorldSoundPacket.md) currently has no AI consumer. |

## Delivery order

| Step | Change | Gate to proceed |
| --- | --- | --- |
| 1 | Freeze existing IDs, add a read-only content audit and inventory of unresolved references. Start collecting evidence for chunks and zombie synchronization immediately. | Independent refreshes agree by key, properties and versions. Every count discrepancy has a named cause. Existing worlds still load. |
| 2 | Bind a world to one dictionary and supply the full validated registries at connection. | A new and a restored survivor reach the world. The same saved item keeps its type. Missing or mismatched content fails before world writes. |
| 3 | Introduce typed item instances and one additional usable family. In parallel, build the read-only spatial index for a small region. | Two players compete for one new item, use it once, see the result and retain it after restart. A wall prevents a remote pickup. |
| 4 | Persist one changed window and the resulting glass. Implement the necessary observer and reload paths. | Existing viewers, a late joiner and a returning client agree on the same square, collision and contents, including with a stale cache. |
| 5 | Verify one remote zombie, then server perception and movement in that region. | Both clients see the same zombie appear, follow a sound, route around obstacles and survive observer changes. The simulation continues without client decisions. |
| 6 | Add authoritative health, combat, corpse inventory and population transitions. | A hit, death, contested loot and restart produce one consistent result without a duplicate zombie or item. |
| 7 | Expand item families and character rules. Add professions, traits, XP, needs, equipment, crafting, repairs and timed interactions. | A saved character retains every supported grant, cost, skill and item state. Interrupted actions cannot duplicate resources. |
| 8 | Expand the spatial index to the full supported map, interiors, streaming, construction, loot and discovery. | Cold and warm clients agree after travel, edits, concurrent interaction, unloading and restart. |
| 9 | Add vehicles, occupants, parts, fuel, damage, towing and collision. | Driver, passenger and nearby observer agree after switching seats, losing packets, leaving and rejoining. |
| 10 | Add climate, light, fire, utilities, erosion, farming, animals, foraging, hunting, fishing and ambient events. | Replaying a seeded scenario through a save boundary preserves state and produces consistent effects. |
| 11 | Complete shared systems, factions, trade, safehouses, maps, radio, moderation, roles, access controls and server management. | Authorization, cancellation and ownership checks hold across reconnects and simultaneous operations. |
| 12 | Close the [packet matrix](#roadmap-for-the-entire-game-packet-registry), including supported authentication and multiplayer variants. | Each direction and variant has evidence, malformed-input tests, an owner, observable outcomes and an explicit support status. |
| 13 | Verify production operation, migration and packaging. | Windows and Linux run from one binary, survive load, loss, corrupt cache and recovery drills, and pass the rights review before distribution. |

The [catalog audit](CATALOG.md#texture-and-clip-audit) and the implementation
of [step 2](protocol/packets/game-043-RequestData.md#local-verification-on-2026-12-26)
passed the [one-client creation and restore check](protocol/SOLO.md).
The same session series exercised portions of steps 3, 4, 6, 7 and 8.
The current scope defers step 5 and the animal and administration work.
A separate [driving session](VEHICLES.md#driving-session) added protocol evidence for step 9.
Steps 9–13 have partial coverage. Next verify one shared container under
contention, a second observer of the impact and a late join with a cold
cache. Existing simultaneous-client checks predate the expanded catalog.

## Content and database

### Establish the input set

See [catalog coverage and refresh](CATALOG.md) for the frozen input,
ID policy, counts and unresolved keys. The first stage covers declarations
and selected facts. Check effective defaults, runtime additions, placements
and client behavior as each family becomes playable. Before changing the
wire dictionary, validate every [component version](protocol/packets/game-043-RequestData.md#sprite-versions-required-by-the-client)
and its ordering against independent client evidence.

### Separate definitions from an evolving world

The catalog, exact dictionary binding and selected immutable spatial
indexes exist. General mutable chunk storage is planned. Keep refresh
tooling out of the binary.

| Store | Data and keys | Access |
| --- | --- | --- |
| `data/catalog-<build>-<checksum>.sqlite3` | `catalog` keyed by kind and name with reverse ID lookup, properties and a build manifest | Read-only cache restored from the executable. |
| Same content file | `base_chunk` keyed by map and chunk X/Y, with bounded ordered layer data, floor ranges, room references and spatial metadata | Read on demand off the tick. Use compact chunk blocks and indexes. Avoid a relational row per tile occurrence. |
| `data/map.cache` | Exact terrain bytes followed by structure bytes. No mutable state. | Verified and loaded once before simulation. Rebuilt from the executable on content changes. |
| Existing `data/players.sqlite3` | `world_dictionary` binds the reset ID to the game build and exact transmitted dictionary. | Pin identity before validating saved items. Keep the existing character and instance records authoritative during migration. |
| Same writable file | Chunk revisions, changed or removed objects, new objects, per-player exploration, population summaries and unique persistent actors or corpses | Write only changes. Commit related transfers, ownership and revisions together. Keep snapshots and network messages reproducible from committed state. |

**Upgrade without renumbering.** Back up the writable database. On a copy,
verify the original 55 keys against all saves, floor records, container
trees and carried furniture. Preserve `Bag_Schoolbag` at 43 and `Moveable`
at 54. The loot and dictionary positions of `Hat_Fedora` and
`Hat_Visor_WhiteTINT` differ. Always resolve loot by name. Append missing
active items deterministically, then entities, in the shared register.
Never reuse a retired ID. On subsequent upgrades freeze existing entity
IDs too. The [current encoder](../crates/protocol/src/world.rs) infers
IDs from list position, so it needs an explicit mapping before it can
represent interleaved or retired records. Keep unsupported migrations
closed until the wire representation is verified.

Do a dry run, compare old and new decoded ownership and re-encode supported
saves. Validate the entire candidate before committing the binding in one
transaction. A conflict rolls back. Recovery restores a matched content
file and database backup. [Bootstrap](../crates/server/src/bootstrap.rs),
the tick and the [carton worker](../crates/server/src/profiles/inventory/cartons.rs)
share the validated inventory definitions. Keep ID and full-type lookups
independent of the number of registered items. Keep the character
editor allowlist independent from the registry.

Measure the real encoded [connection details](protocol/packets/game-043-RequestData.md#connectiondetails).
The observed block was 133,393 bytes. Ruzoid currently requires a block
strictly below 204,800 bytes. The [synthetic test](../crates/protocol/tests/world.rs)
uses 5,093 generated names. The default [catalog transfer](protocol/packets/game-043-RequestData.md#local-verification-on-2026-12-26)
uses 120 parts. The client accepted this transfer. Verify retransmission,
concurrent slots and startup memory under load. Multi-window
flow control is **UNVERIFIED**. Never truncate a registry to fit.

### Make registered items usable

Track readiness per full type and operation. Count definitions resolved,
save records verified, transfers verified, usable actions and stock-client
results independently. A registered item cannot enter loot, crafting or
the editor until its necessary paths work. A tile can be a floor, overlay
or component of a larger object. Being a sprite alone never makes it
placeable or portable.

* Keep one definition and many instances. Each instance has one stable
  ID, owner or parent, revision and typed deviations from defaults.
  Model condition, uses, weight, hand and worn references, child items,
  mixtures, attachments and food state only for supported categories.
  Keep game rules in `world`, version-253 encoders in `protocol` and
  durable ownership changes in `server`. Plan a caller migration before
  replacing the public clothing-centric API.
* The [solo check](protocol/SOLO.md) covered a crafted rag, grouping,
  direct storage and rejoining. Next verify two competing claims for
  the same item, and prove one consumable including
  partial use, refusal, status change and restart. [Eating](protocol/packets/game-090-EatFood.md)
  has only a recorded server direction in the listed runs.
  [Drinking](protocol/packets/game-091-Drink.md) alone cannot identify
  a source. Confirm the whole action before consuming anything.
* Expand through clothing and bag variants, drainables and [fluids](FLUIDS.md),
  weapons and parts, keys and rings, literature and maps, alarms, radios,
  moveables and animals. Add resource consumption and recipe outputs
  together. Reconcile all families against `scripting/objects/ItemType`.
  Preserve local loot policy versions and never reroll initialized storage.
* Bound expanded counts, depth, weight, serialized bytes and queued
  messages. Audit the current 4,096-byte record, 32-instance bag tree,
  32,768-byte character limit and 4,096 world drops before increasing
  inventory density. Verify the smallest supported MTU. Reject impossible
  saves before accepting a move. One transaction must preserve total
  ownership across disconnects, rollback and restart.

## Map and spatial queries

1. **Compile the base.** Extend [map discovery](../tools/map-discovery.md)
   to process all 4,065 expected header/pack pairs for this build. A file
   cell contains 32 × 32 chunks of 8 × 8 tiles. Keep signed elevations,
   ordered layers, room and building references, stairs, wall edges,
   window and door variants, container slots, multi-tile footprints and
   attachment rules. Audit zones, basements, procedural overlays and
   erosion separately. Unknown geometry stays unavailable for interactions
   and routing. Never silently turn it into walkable space.
2. **Resolve identities.** Distinguish an immutable tile definition, a
   square, an object instance, its temporary list index and a compartment.
   Give base objects deterministic keys using the pinned map and original
   placement, and additions a separate durable key. Resolve packet indices
   against the current ordered square and the observer's disclosed state.
   Invalidate stale references on reorder or movement. Check legacy
   storage, floor drops and [moved furniture](CARTONS.md) against the
   resolved objects before moving to general deltas. One object has one
   loot source.
3. **Load nearby chunks.** A bounded worker reads, validates and decompresses
   immutable chunks. The tick merges saved changes and publishes a revision.
   Coalesce duplicate reads, reject stale results, prefetch edges and pin
   chunks with users or pending writes. Evict only after commits. Keep
   [network loading cells](protocol/packets/game-039-ServerMap.md) separate
   from file cells and the [player visibility index](../crates/world/src/visibility.rs).
   Use the same geometry for swept movement, diagonal clearance, interaction
   range, line of sight, noise and AI. Check crossings between reports,
   including floors and chunk boundaries. Confirm correction behavior
   before enabling client-facing movement rejection.
4. **Persist changes.** Start with [a window](protocol/packets/game-089-SmashWindow.md)
   and [glass](protocol/packets/game-137-AddBrokenGlass.md) on the adjacent
   square. Validate both against the same action, even if the reports
   arrive separately. Commit one transition, update collision and invalidate
   affected paths. Then verify [doors](protocol/packets/game-197-SyncIsoObject.md),
   locks, barricades, containers, destruction and building. A sound cue
   cannot change an object. Do not trust reported health or locks.
5. **Reconcile views.** Start from the last committed chunk revision, send
   one initial representation per viewer, then replay newer changes.
   Never resend a drop already represented by the baseline. A stale
   snapshot must not overwrite live edits. Test a new cache, a matching
   cache, a stale cache, an absent override, a changed chunk, interrupted
   transfer, logout, unload and return. Distinguish client cache CRC,
   internal save integrity and the server's own revision.

| Client requirement | Work and evidence |
| --- | --- |
| Terrain | Keep [41](protocol/packets/game-041-RequestZipList.md) request identities. Validate the applicable [42](protocol/packets/game-042-NotRequiredInZip.md) cache result. For edits, prove complete version-253 save serialization, compression, checksums and reassembly with [40](protocol/packets/game-040-SentChunk.md). Local database blocks are private. Never transmit them as chunk saves. [44](protocol/packets/game-044-ChunkNotReady.md), stale removal and cancellation remain **UNVERIFIED**. |
| Object state | [216](protocol/packets/game-216-ChunkObjectStateRequest.md) already schedules some persisted placements. Verify [215](protocol/packets/game-215-ChunkObjectStateResponse.md) by object class and index. Check each grid size, floor and mismatch case. A request does not acknowledge receipt. |
| Interior and map UI | Recompute affected indoor regions for [194](protocol/packets/game-194-IsoRegionClientRequestFullUpdate.md) and [193](protocol/packets/game-193-IsoRegionServerPacket.md). Separate private exploration, shared symbols, player location permissions and room lights from terrain. Persist exploration by reset and player. Check nonempty [metadata](protocol/packets/game-110-MetaData.md) against factions and zones. |

## Zombie simulation

**Keep the brain in Rust.** The client reference
`popman/NetworkZombieSimulator`, `characters/NetworkZombieAI` and
`characters/IsoZombie` distinguishes local and remote simulation, looks for
a loaded square on creation and expires stale remote actors. A major
compatibility question is whether a stock client accepts *all* interactions
with a permanently remote zombie. Test this before building a horde.

1. **Prove one visible actor.** Verify outfit selection and skin, persistent
   identity, a separate short-lived online ID, initial position and
   observer readiness. Check the recorded [48](protocol/packets/game-048-ZombieSynchronizationUnreliable.md)
   and [49](protocol/packets/game-049-ZombieSynchronizationReliable.md)
   variants before use. Exercise idle refresh, movement, late joins,
   disappearance, re-entry and stale ID reuse. [45](protocol/packets/game-045-ZombieList.md)
   assigns simulation responsibility. [55](protocol/packets/game-055-ZombieControl.md)
   selects a target. [51](protocol/packets/game-051-ZombieRequest.md)
   concerns missing actors. Never use these interchangeably.
2. **Prove authority.** First test observers without delegated decisions.
   Check client prediction, attack reactions and expiry with two clients
   and packet loss. If a client requires a local role for presentation,
   verify that role separately and limit it to one live session generation.
   Validate [46](protocol/packets/game-046-ZombieSimulationUnreliable.md)
   and [47](protocol/packets/game-047-ZombieSimulationReliable.md) against
   assignment, rate, visibility, movement, geometry and current server
   state. Never accept client-created zombies, arbitrary targets, damage,
   death or inventory. Revoke on disconnect or loss of relevance. If the
   client cannot reconcile this model, report the incompatible interaction.
   Authority handoff, masks and delivery transitions remain **UNVERIFIED**.
3. **Simulate nearby actors.** Use a fixed test seed and reproducible input
   traces. Model idle, wandering, investigating verified noise, pursuit,
   last-known position search, obstacle interaction, attack, stagger,
   falling and death as Ruzoid rules. Feed the spatial index only committed
   noises, including one validated shout. Share line-of-sight and movement
   queries with survivors. Use bounded local path searches, cached routes
   invalidated by revisions, local separation and deferred replanning.
   Recheck target life, range, cooldown and obstruction at impact. Never
   derive damage from animation alone.
4. **Close the combat loop.** Establish health and injury state before
   applying hits. Verify [152](protocol/packets/game-152-PlayerHit.md)
   with nested 156, [159](protocol/packets/game-159-ZombieHitPlayer.md),
   obstacle damage, [death](protocol/packets/game-053-ZombieDeath.md) and
   corpse access. Validate weapon ownership, ammunition, angle, reach,
   timing and duplicate strikes. Atomically settle death, inventory,
   corpse and population count. Test a disconnect at each transition.
5. **Scale outward.** Keep detailed agents near players and population
   counts in inactive regions. Pin unique or wounded actors where required.
   Materialization consumes a count exactly once. Demotion returns a living
   actor once. Track births, deaths and migration across region boundaries.
   Persist transitions, prevent visible respawns and test overlapping
   player windows. Budget active agents, path expansions and outgoing
   bytes per tick. Coalesce motion while preserving ordered lifecycle
   messages and pending removals. Check for starvation of login and chat.

Exact vanilla AI parameters, population distributions, attack timing and
stock-client acceptance of server-only simulation remain **UNVERIFIED**.

## Roadmap for the entire game packet registry

All 306 names and ordinals match `network/PacketTypes.PacketType`, the
[registry](protocol/REGISTRY.md#all-registry-entries) and individual
[packet pages](protocol/packets/README.md#game-packets). Each ID has one
primary work group below. Shared actions still involve multiple systems.
These are planning groups, independent of the client's handler masks.

**Used** means a fixture and a reviewed server path, including partial
handling. **Fixture only** means a captured form with no reviewed live
path. **Source only** means a synthetic test without a captured test. This includes [36 specific server paths](protocol/REGISTRY.md#runtime-routing). ID 149 has a fixture for a different variant from the short reconciliation path.
Used and fixture-only tests together cover 122 IDs. Including the 36 source-derived paths gives 146 IDs with some runtime behavior. This is a
snapshot of codec evidence, independent of how many actions work in game.

| Group | IDs | Total | Used | Fixture only | Source only | Scope |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| Session, world setup and lifecycle | 0–12, 38, 43, 100–108, 115–117 | 27 | 15 | 0 | 12 | Entry, denial, clocks, settings, coop and conditional authentication |
| Survivors and health | 13–28, 33–37, 87, 93, 96, 167–172, 209, 298 | 32 | 21 | 0 | 11 | Movement, appearance, needs, consent, XP, death and respawn |
| Terrain, indoor regions and maps | 39–42, 44, 110–111, 118–119, 193–194, 215–216 | 13 | 8 | 1 | 4 | Loaded areas, cache replacement, visibility, private exploration and symbols |
| Inventory and crafting | 90–91, 120–122, 125–128, 134–136, 140–141, 143, 146, 149–151, 300–302 | 22 | 8 | 0 | 14 | Ownership, timed actions, food, item lists and entity resources |
| Map objects and construction | 89, 94–95, 123, 129–133, 137–139, 142, 196–197, 199–201, 205–206, 211–212, 214 | 23 | 10 | 1 | 12 | Doors, windows, placement, remains, damage, lighting and overlays |
| Zombies | 45–57, 97, 99, 182, 202 | 17 | 0 | 4 | 13 | Population, replication, attacks on bodies, appearance and death |
| Combat | 152–166, 173–176 | 19 | 2 | 0 | 17 | Targetless shove reports only. Damage, ammunition, wounds and statistics remain open. |
| Wildlife and gathering | 29–32, 58–67, 124, 217–218 | 17 | 1 | 0 | 16 | Animal ownership, tracks, foraging and fishing |
| Vehicles | 68–86 | 19 | 12 | 2 | 5 | Spawn, physics, seats, attachments and removal |
| Environment and audio | 88, 92, 98, 177–181, 183–185, 188–192, 203–204, 207, 219 | 20 | 6 | 0 | 14 | Ambient events, fire, annotated maps, sound and weather |
| Shared systems and metadata | 144–145, 147–148, 198, 208 | 6 | 2 | 0 | 4 | Explicit vanilla commands and validated data per subsystem |
| Community, zones and trade | 195, 242–254, 261–268, 279–288 | 32 | 7 | 2 | 23 | Membership, safe areas, ownership and atomic exchanges |
| Chat and radio | 112–113, 210, 213, 269–278, 292–297 | 20 | 14 | 0 | 6 | Channels, commands, radio range and permissions |
| Operations and restricted actions | 109, 114, 186–187, 220–241, 255–260, 289–291, 299, 303–305 | 39 | 4 | 2 | 33 | Roles, moderation, tickets, diagnostics, administration and debug actions |
| **All** | **0–305** | **306** | **110** | **12** | **184** | |

### How to implement each group

1. **Start from an observable action.** Record the variant, sender,
   connection stage, delivery, authority, required state, refusal and
   observer outcome on its existing page before extending coverage.
   Maintain a status for each direction and variant. The six [nested
   strikes](protocol/packets/game-152-PlayerHit.md) 153–158 belong only
   inside 152. Implement server-originated traffic on the send path. Check
   inbound permissions independently.
2. **Prioritize evidence.** Close the 110 partial or active paths with
   behavioral tests. Use the 12 fixture-only cases when the world owner
   exists. Of the 184 source-only IDs, 31 have at least one observation
   in the registry's original five runs. Start by checking availability of
   sanitized evidence for 46–49, 53, 90, 136, 159, 193 and 202.
   A historical count does not establish that the bytes remain
   available. Record missing cases explicitly. For unavailable server
   messages, keep synthetic work offline until there is independent
   client evidence. Never promote generated output by capturing it back.
3. **Implement verified forms.** Use [structural validation](../crates/protocol/src/reference.rs)
   for bounded inspection and independently check each operation at its owner.
   Record source-derived live forms separately from captured tests. Use
   typed codecs and real sanitized fixtures where available, including
   truncated, oversized, malformed and wrong-direction tests. Follow
   [coverage recording](protocol/VERSION.md#readme-packet-coverage).
   Check channels, packet sizes, retries and ordering with [RakNet](../crates/net/src/send.rs).
   The [current join queue](../crates/server/src/udp/join.rs) normally caps
   player actions at 2,400 bytes. A recorded [46](protocol/packets/game-046-ZombieSimulationUnreliable.md)
   reaches 2,521 bytes. Use separately bounded simulation batches and
   byte budgets. Avoid raising every input limit.
4. **Route by stage and authority.** Use the current admission and tick
   owners. Parse and validate before mutation. Keep the two-byte game ID
   intact above 255. Add a typed action only where state can change.
   Lifecycle notifications, snapshots, transport and retries stay
   observational. Reject unrecognized command and component variants.
   [ClientCommand](protocol/packets/game-198-ClientCommand.md) requires
   explicit module and command schemas. Keep administrative, authentication,
   debug and optional paths subject to verified prerequisites and roles.
   Never return a fabricated checksum, authentication or success result.
5. **Commit once.** Apply [EventManager](EVENTS.md) once per validated
   logical action after checking generation, permissions, replay, range,
   rate and resources. Keep actor and identity fixed. Document editable
   parameters and cancellation in the event table. Recheck changes, current
   revisions and generation before submission. Hold reservations across
   pending writes without blocking the tick. Publish one outcome after
   completion, then send committed state to eligible recipients. A veto or
   conflict must leave no partial writes or success messages. Use only a
   verified refusal or correction path.
6. **Prove the result.** Test successful mutation, invalid replacements,
   priority, cancellation, stale sessions, duplicate delivery, concurrent
   claims, write failure, restart and late observers. Update the registry
   and distinguish structural coverage, live use and observed client
   outcomes. Keep conditions that cannot be exercised in the current
   no-Steam profile explicitly **UNVERIFIED**.

### Completion criteria

* A clean host runs from a single distributed executable. A saved
  world reopens with its mutable data after moving directories.
  Neither normal startup nor recovery reads client files.
* Publish counts of resolved and operational item types by family, tile
  coverage by property and behavior, unresolved map placements and supported
  packet variants by direction. Reconcile all 306 entries, including
  nested and conditional paths. Record every unsupported branch.
* Exercise the neighborhood scenario with two stock clients and repeat
  with packet loss, a cold cache, a stale cache, one disconnect and a
  restart. Check item conservation and actor identity in SQLite and the UI.
* Measure p95 and p99 tick time against the 50 ms interval, missed ticks,
  queue saturation, active chunks, memory, path work, bandwidth per viewer,
  save latency and restart time under sparse and dense populations. Start
  with one and two players, then increase concurrency. Existing transport
  stress tests establish no AI or gameplay capacity target.
