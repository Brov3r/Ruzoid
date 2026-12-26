# Running Ruzoid

## Player services

The [event manager](EVENTS.md) handles admission, player interactions
and equipment policies. After local entry acknowledgment, the tick owns player visibility, chat
membership and medical invitations. General chat reaches all confirmed
players except the author. Say and shout use horizontal distances strictly
below 30 and 60 tiles. Messages containing angle brackets are rejected to
keep untrusted markup out of the client. Private conversations are bound
to two live sessions, with up to 16 partners per player. A departure
revokes both memberships. **UNVERIFIED** — whether a remaining client's
old tab is reusable after the other party reconnects.

An accepted [medical request](protocol/packets/game-035-RequestMedicalCheck.md)
allows one [inspection](protocol/packets/game-024-BodyDamageUpdate.md) of
that survivor within 30 seconds. The requester must still be on the same
floor within two tiles on each horizontal axis. A valid inspection does
not authorize treatment or inventory access.

After entry, [command requests](protocol/packets/game-113-ReceiveCommand.md)
share the four-per-second social budget. `/help` and `/version` return
private server messages. Other commands, arguments and administrative
requests receive a fixed private refusal. The server never logs or echoes
the submitted text. These two commands cannot change world state.

The [standalone sound](protocol/packets/game-183-PlayWorldSound.md) relay
accepts only `SmashWindow` at most one tile away per horizontal axis on
the same floor. It allows two attempts per second within the shared effect
budget. Only current observers within 70 tiles per axis can receive it.
This cosmetic cue cannot break a window or create AI noise. The cue
alone does not establish that a [supported pane](../tools/map-discovery.md#window-candidates)
exists on that square.

The medical invitation itself also expires after 30 seconds. Accepting
it once consumes the invitation and opens the inspection window. Leaving
the server invalidates any grant tied to that connection.

The [timed window action](protocol/packets/game-122-NetTimedAction.md#choosing-the-side-of-a-building-window)
accepts either adjacent tile of a registered pane. The actor must stay
on the same side until submission. The opposite tile receives glass
only if its static surface is clear and no glass already exists.
`smashed_windows` and `smashed_windows_over_beds` retain the original
host-side records. `window_impacts` records the other strikes with their
side, index and destination. Startup checks all three against the same
map index and refuses duplicate panes for one reset.

An accepted [bare-handed window strike](protocol/packets/game-167-PlayerDamage.md#bare-handed-window-strike)
injures one healthy hand or forearm. A held plain supply such as a rag
stays in hand and provides no protection. The server persists that injury
with the pane and sends the body snapshot to the owner after commit.
Existing injuries remain in place. Once all four limbs are affected,
the server rejects further bare-handed strikes. Bleeding progression
and healing are outside the current simulation.

The injured player can [apply a clean rag](protocol/packets/game-122-NetTimedAction.md#applying-a-rag-to-oneself)
from their main inventory. The rag must be unequipped. A successful
action covers the bleeding, consumes one item and grants First Aid XP
once for that wound. Health and any embedded glass stay unchanged.
Hemophobia adds 50 panic up to 100. The dressing, XP and panic are
saved together. Removing a clean rag with positive life returns one
rag to the main inventory and exposes the original wound. Its bleeding
resumes. Reapplying a dressing to that wound earns no further XP.
Hemophobia also adds panic on removal while the bleeding timer is
positive. Treating another survivor, worn-out dressings, infection
progression and panic decay remain unsupported.

Before copying to the action queue, the UDP owner allows 32 combined reports
per second per connection for IDs 16–19, 23, 24, 113, 134, 183 and 209. Excess traffic produces
at most one warning per connection every 30 seconds. Only ID 18 may exceed
the normal 2,400-byte action limit, up to 7,375 bytes for 32 garments and
a weapon. The tick enforces the narrower per-action limits independently.

Each second, one player may request one roster, issue four social requests
and submit up to 40 presentation and radio events. A separate bounded
queue protects entry and departure reservations. The network side checks
observer generations before forwarding visual events. Each observer has
32 service and 32 effect slots. Overload can drop optional events before
transport. Server time and dry puddles refresh every ten active seconds.
Dry weather and lighting refresh every ten game minutes, currently 37.5
active seconds. Cloud cover, wind, morning fog and temperature depend
on the local calendar and world reset. Precipitation remains disabled.
The clock pauses when empty or offline. Older worlds without a clock row
start at the original 09:00 on July 9, 1993 exactly once.
`world_clock` stores cumulative active milliseconds. The worker saves it
with changed positions, on departure, at shutdown and after 30 active
seconds without movement. A crash can lose time since the last successful
checkpoint. Queue saturation postpones a checkpoint until capacity returns.

At confirmed entry the tick publishes empty towing and metadata lists
only when their respective registries are empty. Up to eight vehicle
queries per second can check two IDs each against the loaded [fleet](VEHICLES.md).
A known out-of-range car is removed only from the requesting view.
The [operating CarNormal](VEHICLES.md#operating-sedan) uses its own
reset-scoped record. Its pose and charge share the periodic checkpoint
transaction with passenger coordinates. Session seats, open doors,
running state and authority are cleared on restart. Driving and
sound on a stock client remain **UNVERIFIED**.

The server and its account commands resolve files relative to the executable
in every build. The working directory does not affect which world is opened.
On first startup Ruzoid creates `server.toml` from the embedded
[template](../server.example.toml) and reads it immediately. Subsequent
starts preserve existing settings and comments. Keep local files private.

```text
Ruzoid.exe
server.toml
data/
    catalog-42.23.0-<checksum>.sqlite3
    players.sqlite3
logs/
```

## Standalone startup

```powershell
cargo run -p server
```

With the default Cargo layout, `cargo run -p server` uses files in
`target/debug/`. A clean build directory can erase a development world.
For deployment, build with `cargo build --release -p server` and copy
`target/release/Ruzoid.exe` on Windows or `target/release/Ruzoid` on Linux
to a dedicated writable directory outside `target/`. When upgrading,
stop the old process and use the same directory to retain the configuration
and saved world. Update launch scripts and service paths to the new filename.
A fresh server needs only the executable. Rust prepares the supported
starting wardrobe, the four regions, time settings and shared network
messages before opening the socket. Startup never reads game installations,
captures or game saves.

On first startup Ruzoid expands the terrain and structure indexes from
the executable and writes a disposable `data/map.cache` (33.13 MiB).
Subsequent starts read the two directories into memory and check each
against its SHA-256 digest in the executable. Updating the binary with
unchanged map data reuses the same file. A missing, changed, truncated
or oversized cache triggers a rebuild. A complete replacement is synced
and renamed in the same directory. Allow space for both copies during an
update. The cache holds no player saves, construction or other world edits.

If cache I/O fails, Ruzoid logs a warning and uses the embedded map in
memory. If neither source can supply a valid map, startup stops before UDP.
The `map indexes ready` record reports `source="cache"`, `source="rebuilt"` or
`source="embedded"` and elapsed `prepare_us` in microseconds. The simulation
uses only memory after startup. See the [startup measurements](PERFORMANCE.md#server-restarts).

Release archives contain the executable alone. Run `.\Ruzoid.exe --version`
or `.\Ruzoid.exe --license` to see the build information or the embedded
Apache license without opening a world. Replace `.\Ruzoid.exe` with
`./Ruzoid` for the Linux commands in this guide.

Windows builds use the project logo and the Cargo package version in
Explorer. On Linux, run `./Ruzoid --desktop` once to export
`Ruzoid.desktop` and `Ruzoid.png` next to the executable. The
[desktop entry](https://specifications.freedesktop.org/desktop-entry/latest/recognized-keys.html)
uses absolute paths and opens a terminal. Place the executable in its
final directory first. Use a UTF-8 path without control characters,
`%` or `=`. The command refuses to overwrite either file.
Headless installations need no desktop files.

Run `.\Ruzoid.exe --catalog` for category counts or
`.\Ruzoid.exe --catalog item Base.Axe` for a single record.
This command opens only the [embedded reference database](CATALOG.md).
On startup Ruzoid checks the catalog next to the executable and restores
a missing or damaged cache from the binary before opening player storage.
The catalog is disposable. Keep `players.sqlite3` and its sidecars private.
The [autonomous world plan](AUTONOMY.md) describes future gameplay,
world storage, map simulation, zombie AI and packet coverage.

When moving a world, stop the server, back up `server.toml` and the entire
`data/` directory, then put both beside the new executable. If upgrading
from a version with configurable storage, remove the old `database` key
from the configuration and place the existing database at
`data/players.sqlite3` before starting. An absent database creates a new
world. Ruzoid does not search other directories for older files.

The `world_state` row stores a random seed and a creation timestamp. The
reset ID, emergency station and poisonous foods stay stable across restarts.
Character saves use item IDs assigned by this server. Profiles produced
during earlier experiments with a different item ordering are incompatible.
The [connection registry](protocol/packets/game-043-RequestData.md#independent-server-definitions)
preserves the original 55 keys. On the first normal startup with the
expanded catalog, Ruzoid records the build, reset ID and exact dictionary.
Back up existing worlds before upgrading. A mismatch on subsequent starts
stops startup before UDP. Restore the matching executable and database
backup together or migrate explicitly. Never clear a binding to silence
a compatibility error. There is no automatic conversion of unknown saves.

The INFO startup summary identifies the Ruzoid and game versions, mode,
name, endpoint, player limit, world transfer sizes, password protection,
registration, deadlines and log thresholds. It never includes secrets.

The process listens until Ctrl+C. On shutdown it releases the admitted
characters, drains submitted writes and waits for the last checkpoint. A
[save notification](protocol/packets/game-108-ServerQuit.md#save-barrier)
goes only to entered players after a clean checkpoint history. The listener
waits up to two seconds for transport acknowledgments before disconnecting.
A checkpoint error suppresses the notification and makes shutdown report
a failure. File logging drains at exit.

### Stationary receivers

Optional `world_radios` records identify running battery devices by world
reset, XYZ tile and object index. Only verified existing radio objects
belong in this table. It starts empty. A network message cannot install a
device. The loader accepts at most four records per active reset to bound
the initial delivery queue. Each records `installed_ms` on the saved
active-world clock, `initial_charge` in (0, 1] and `minute_drain` in
[0.0001, 1] per in-game minute. A future timestamp prevents startup.
The [battery simulation](../crates/world/src/radio.rs) replays consumption
from the calibration through the current checkpoint. Stopped worlds
consume no charge. Exhaustion turns the device off. Manual on/off actions
and replacing batteries still require independent authorization.

## Configuration

Settings are read once before startup. New files use loopback defaults.
An empty file, unknown keys, invalid values or a failed write stop startup. The TOML
size limit is 64 KiB.

| Key | Default | Meaning |
| --- | --- | --- |
| `name` | Ruzoid | Display name in startup logs. The verified offline pong has no server name. |
| `bind` | 127.0.0.1 | Concrete IPv4 address, also used in the direct handshake. |
| `port` | 16261 | UDP port, 1–65535. |
| `motd` | empty | Public welcome text, up to 4096 UTF-8 bytes. LF becomes ` <LINE> `. The encoded string must fit 32767 bytes. |
| `faction_map` | false | Enable one-second map position updates and identity lookups for other connected members of the same committed faction. |
| `banned_ips` | [] | IPv4 addresses refused during offline admission. |
| `password` | empty | Server transport password. Up to 71 UTF-8 bytes. Empty permits a passwordless transport. |
| `rcon.password` | empty | Separate administration secret reserved for RCON. There is no RCON listener yet. |
| `auth.max_players` | 32 | Concurrent player slots including pending checks, 1–128. |
| `auth.pending_handshakes` | 256 | Unauthenticated transports allowed at once, 1–1024. The reserve is independent of game slots. |
| `auth.auto_register` | true | Allow first use of a valid unclaimed name to create an account. |
| `auth.allow_non_ascii` | false | Allow non-ASCII names, subject to length and punctuation rules. |
| `auth.max_accounts_per_ip` | 0 | Maximum online registrations from one IPv4 address. Zero disables the quota. |
| `auth.ping_limit_ms` | 0 | Reject high latency on Login. Zero disables the limit. |
| `auth.attempts_per_minute` | 30 | Maximum Login attempts per IPv4 address per minute, 1–6000. |
| `auth.login_timeout_secs` | 15 | Total time for receiving Login and completing account checks, 1–600 seconds. |
| `logging.console` | info | Terminal threshold. |
| `logging.file` | info | Rolling log threshold. |

The two configured secrets are plaintext in this file. Restrict its file
permissions and backups. Never reuse an account password here. The server
computes the [Build 42 transport value](protocol/packets/raknet-09-ConnectionRequest.md#password-boundary) once before
starting Tokio. It is replayable on the wire. Keep the listener on a trusted
network. Encryption, public Internet hardening and NAT traversal are outside
the tested profile.

Each log destination accepts `off`, `error`, `warn`, `info`, `debug` or
`trace`. Disabled outputs start no writer. Severity filtering occurs before
formatting and the global threshold skips events disabled on both outputs.
Lifecycle events use info, recoverable packet warnings are rate limited,
and session diagnostics use debug. The file writer keeps the existing
10 MiB rotation, ten active files per ZIP and 50-archive retention policy.

### Trade history

The default info log records `trade completed` after SQLite commits. Each entry
includes the timestamp, `trade_id`, world reset, both persistent player IDs and
two lists of (instance ID, catalog name) in the indicated directions.
`trade cancelled` identifies a closed active exchange and its reason.
`trade failed` records the affected owners and the database error. Offer edits
and invitation traffic do not produce completed trade records. No chat, item
notes, credentials, network addresses or item payloads are added to these entries.

The same transaction updates both character inventories and writes the durable
journal. Log rotation or disabled file logging cannot remove this history.
Use a read-only database connection to inspect the most recent transfers.

```sql
SELECT h.id, datetime(h.completed_at, 'unixepoch') AS utc, h.reset_id,
       i.source_id, i.destination_id, i.item_id, i.registry_id, i.type_name
FROM trade_history AS h JOIN trade_items AS i ON i.trade_id = h.id
ORDER BY h.id DESC, i.source_id, i.item_id LIMIT 100;
```

Only committed transfers appear here. Failed and cancelled exchanges have no
transfer rows. History is kept across world resets without an automatic purge.

### Session diagnostics

Follow one connection by `client_id` within a server run. At info level,
authentication records the account ID, escaped username, slot, registration
result, elapsed time and available RTT. The first acknowledgment of world
entry adds the online ID, returning-character flag, entry time and confirmed
population against capacity. Disconnect records the last stage, reason,
session duration and remaining online count. Times start at the second
RakNet open request. An authenticated player still loading the map does
not count as online.

Use debug for handshake timing, MTU, login refusals, early transport exits,
inventory commits and cancellations. Refusals omit free-form ban reasons.
For an unsupported [timed request](protocol/packets/game-122-NetTimedAction.md#server-rejection)
look for `declined timed request`. The entry correlates the session and
reference with a catalog action name or `Other`. A window refusal can
also identify a missing map binding, invalid stance or conflicting work.
See the [offline replay](protocol/SOLO.md#fast-local-replay) for a quick
check without starting a client.
Packet diagnostics at trace include the ID and length without the payload.
Startup reports counts and time spent verifying inventories. A full database
queue delaying submissions by at least one second emits at most one warning
per 30 seconds. A failed transaction reports the session, player, action,
world reset and error at the worker.

## Account storage

Startup initializes or migrates SQLite schema version 3 before opening UDP.
Account commands share the database with a running server. They use console
logging only, leaving the server's file rotation lock untouched. For `create`
and `verify`, pipe one UTF-8 password via standard input from a trusted source.
Never pass a password as a command-line argument.

| Command | Operation |
| --- | --- |
| `.\Ruzoid.exe account create NAME` | Create a password account for the game, including when registration is closed. |
| `.\Ruzoid.exe account verify NAME` | Check a password locally. Upgrade a version 1 verifier only after proving the original password. |
| `.\Ruzoid.exe account ban NAME [REASON]` | Deny future logins for this name, including unregistered names. The optional reason is public. |
| `.\Ruzoid.exe account unban NAME` | Remove an existing name ban. |

New names require 2–32 UTF-16 code units. Uniqueness and bans use Unicode
lowercase keys. Login requires the stored spelling. Only the local command
can provision `admin`. This name confers no administrative privileges.
Bans apply on the next login. They do not evict an active connection.
A public ban reason may use up to 256 UTF-8 bytes without control characters
or `#`. For example, `.\Ruzoid.exe account ban Tester "Rule violation"`.

A local password may contain 1–1,024 UTF-8 bytes without line breaks or NUL.
The CLI derives the [Build 42 credential](protocol/packets/game-001-Login.md).
Server storage uses Argon2id with 19 MiB, two passes, one lane and a random
16-byte salt per account, following the [OWASP password storage guidance](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html).
The database stores the salted verifier, account name, last successful login
time and registration IPv4 address for online accounts. Protect database
files and backups. The credential sent by the game is replayable.

Legacy accounts stay reserved until a successful local `verify` converts
them. A migration collision between case variants stops startup without
discarding the original records. SQLite and hashing run on one blocking
worker. Its queue holds one outstanding operation per configured player
slot, enough for a full wave of logins or profile requests. The UDP loop
continues servicing peers and retransmissions during password checks.
Disconnected sessions may leave work in the queue until the worker reaches
it. Login deadlines still apply. Increasing the queue does not increase
the hashing throughput of the single worker.

### SQLite layout

The database is `data/players.sqlite3`. The server initializes the
account schema before opening UDP, then prepares character storage and
restores the world. Offline account commands only initialize account
storage. The schema version is recorded in `PRAGMA user_version`.

| Table | Persisted fields and scope |
| --- | --- |
| `players` | Numeric account ID, original name, unique lowercase lookup key, salted PHC verifier, credential format flag, registration IPv4 as an integer, creation time and last login. Local accounts can lack an IP or login timestamp. |
| `player_ip_history` | Primary key `(player_id, ip)`, first and last confirmed entry timestamps and a connection count. IPv4 uses the same integer format as registration. |
| `support_tickets` | Positive ticket ID, account ID, private message, creation time and staff viewing flag. Each account can store up to ten distinct messages. |
| `bans` | Lowercase name and public reason. A name can be banned before registration. IP bans live in `server.toml`. |
| `world_state` | One row with the world seed and creation time. The server derives the reset ID from the saved world. |
| `world_dictionary` | Single binding to the reset ID, game build and exact binary dictionary. Created transactionally with world preparation. Public options and slot numbers are excluded. |
| `characters` | Primary key `(player_id, reset_id, slot)`, world version, X/Y/Z, creation time and a binary character record. The current schema accepts slot zero and version 253. |
| `floor_drops` | Insertion order, reset ID, item instance ID, tile X/Y/Z, unframed item record and the matching [AddItemToMap](protocol/packets/game-129-AddItemToMap.md) message. Each instance ID is unique within one world. |
| `stationary_containers` | Operator-verified object slots, capacity, optional initial item and durable initialization flag per reset. |
| `door_states` | Explicit open, lock, key-lock and key ID values for a verified ordinary door at ground level. |
| `map_door_changes` | Sparse position and positive revision per reset, tile, signed floor and ordinal for a changed [single leaf](protocol/packets/game-197-SyncIsoObject.md#additional-single-leaves-and-double-doors). |
| `map_group_changes` | One committed state per verified [garage](protocol/packets/game-197-SyncIsoObject.md#indexed-garage-groups) or double door. The first fixed end is its key. Startup rejects partial or conflicting identities. |
| `level_corner_impacts` | Impacts on a secondary window sharing a tile with a different pane. Identity includes both floor and ordinal. |
| `window_locks` | Validated saved lock flags for supported window addresses. |
| `factions` | Current owner account and unique faction name per world reset. |
| `faction_members` | Additional members in joining order. A member can join one faction per reset. |
| `faction_tags` | One optional display tag per founder, a unique lowercase tag per reset and packed ABGR color. |
| `stationary_items` | One version-253 root record per stored tree, keyed to a registered container and ordered by insertion. |

Timestamps are Unix seconds. A new character is inserted before the client
receives the creation reply. The binary record includes inventory and
appearance. Reads enforce a 1–32768 byte limit and compare its embedded
position with the coordinate columns. The position is updated in both
representations by one conditional SQL statement. Corrupt or conflicting
records are reported and left untouched. Edited chunks and explored
tiles are not yet persisted. Keep the database and
configuration private when backing them up.

### Inventory and items on the floor

Ruzoid owns the [starter garments](INVENTORY.md#what-identifies-an-item).
A worn slot points to an instance in the character's inventory. The server
accepts one action per session at a time, with up to 16 new requests and
16 chunk lookups per second. A matching timed cancellation (121) bypasses
those limits. [Policies](EVENTS.md) may change the duration before acceptance.

| Action | Default duration | Updates after commit |
| --- | ---: | --- |
| Remove or wear (122) | 1000 ms | Clothing (17) and clean layers (18), refresh hands (19) on removal, private Done |
| Equip in one or both hands (122) | 20 ms | Remove worn layer if necessary, send hands (19), private Done |
| Release held item (122) | 1000 ms, 20 ms before placement | Send hands (19), private Done |
| Root → bag (120) | 288 ms | Private root removal (126), bag addition (125), Done |
| Bag → root or another bag (120) | 720 ms | Private bag removal (126), addition (125), Done |
| Bag → floor (120) | 1200 ms | Private bag removal (126), placement (129), Done |
| Root ↔ bag on the ground (120) | 1000 ms | Removal (126), addition (125), private Done. Only the ground endpoint is public. |
| Root ↔ stationary container (120) | 1000 ms | Removal (126), addition (125), private Done. Subscribers receive only the stationary change. |
| Drop (120) | 10 ms | Private removal (126), placement (129), Done |
| Pick up (120) | 1000 ms | Square removal (132), private addition (125), Done |

Wear requires an unheld root item with a supported canonical location.
Replacing a worn garment leaves the old one in the same inventory. Each hand
references an existing root item. Releasing a shared item clears both hands.
Observers receive the current public hands after their introduction, including
when returning to range. Private bag contents stay out of these updates.
The server checks at most four hand reports per second per session and
corrects a mismatch privately. Reports cannot assign items.

[Carried schoolbags](INVENTORY.md#carried-schoolbags) can receive a direct
pickup. A direct deposit of a worn or held item releases the equipment
references and moves the instance in the same commit. A failed transfer
request with a recognizable header receives a bounded refusal, at most
four per second per session. A pending attempt with the same reference
cannot reject the active operation. Direct bag-to-bag moves, the release
during deposit, the final clothing layer and cross-slot conflicts remain
**UNVERIFIED** with a stock client.
The server does not generate loot or issue bags at creation.

The [ground bag](INVENTORY.md#bags-on-the-ground) duration is local policy.
Transferring a child requires a known placement, an up-to-date view, and
the same distance checks as a pickup. The tick reserves the whole square,
including the parent bag. The stock client's response is **UNVERIFIED**.

A drop requires an unworn, unheld item. Pickup requires the exact instance on a
square already announced to this session. The actor must stay within one
tile per horizontal axis on the same floor at acceptance and submission.
The tick reserves the instance and square to prevent competing moves.
Timed and transfer counters advance independently. A committed or policy-vetoed
reference cannot immediately run again. A new connection has a fresh generation.

The tick accepts up to two [human visual](protocol/packets/game-016-HumanVisual.md)
reports per second. Only an exact match to the saved visual can refresh
observers. Four combined reports of [clothing](protocol/packets/game-017-SyncClothing.md)
and [surface details](protocol/packets/game-018-SyncVisuals.md) per second
can request reconciliation. A well-formed mismatch outside a pending action
gets a private ordered correction if both queue slots are available. No
report can equip a new item, change an ID or set condition or blood levels.
Client behavior after these corrections remains **UNVERIFIED**.

The SQLite worker serializes and compares the previous character snapshot
before replacement. It preserves the latest position at offsets 10 through
21 and the coordinate columns. A placement or conditional removal and
reindexing of later items share the character transaction. Startup checks
offline inventories and floor entries for duplicate instance IDs within
the current reset. Conflicting copies prevent startup without rewriting
the saves. See [storage and migration costs](INVENTORY.md#scaling-and-a-possible-migration).
Limits remain 16 items per square and 4096 per reset.

The visibility index selects recipients by the committed tile even if the
actor has left. The complete automatic chunk window receives live placements,
including its outer tiles. An indexed removal goes only
to sessions that were sent the placement. Initial publication and accepted
chunk crossings schedule persisted placements in the nearby window. Chunk
requests (216) share the same per-generation deduplication set. Each ordered
observer queue drains up to
four entries per tick and closes the slow session on overflow at 4096.
Redisplay after unloading and revisiting a chunk in the same session is
**UNVERIFIED**. A known failure uses a 120 or 122 refusal. A lost
worker result requires a reload. Cancellation must match the session,
reference and action family before worker submission.

### Stationary containers

[Moving an empty box, crate or small chest](CARTONS.md) uses the same durable
storage key at each location. The executable also embeds 33,512 compressed bytes of
placement facts for 4,775 single objects and 12,347 candidate clear floors. These locations are
a subset of the base map. The server checks for occupancy at action time.
The transfer of filled furniture, stacked boxes and rotation are unsupported.

Normal operation requires no registration. The executable contains a
596,664-byte compressed [catalog](../tools/map-discovery.md) of 284,929 candidate
slot addresses for Build 42.23.0. Cargo packs and verifies the supplied index. No extraction
step, game installation, Java, Lua or separate data files are needed to
build or run Ruzoid. Only regenerating the catalog for a new build needs
access to local client media. Startup reports the catalog size, distribution
version and persistent inventory counts.

The server checks an exact address and generates the [initial inventory](INVENTORY.md#stationary-containers-and-initial-loot)
at the first authorized request. The 64,670 slots without a verified loot
policy start empty. Unopened map slots use no database rows.
Empty or looted slots stay empty across restarts. The catalog describes
base-map storage only. The client supplies terrain from its local map.

The optional local command can extend the catalog for the next startup
at a verified tile with known zero-based object and container indices.
It cannot override a catalog entry or create furniture. The separate
22,992-byte [passive trough index](protocol/packets/game-134-RequestItemsForContainer.md#passive-trough-references)
reserves 2,874 object addresses. Earlier manual registrations on those
objects generate a startup warning with the address and stored root count.
The server validates the saved records and reserves their IDs. It neither
publishes those slots nor grants a requested initial schoolbag.

```text
.\Ruzoid.exe container register X Y Z OBJECT INDEX CAPACITY [Base.Bag_Schoolbag]
```

Omit the last argument to start empty. A supplied schoolbag is generated
once per registration at startup. Removing it does not cause a refill.
Repeating a registration fails without overwriting existing state.
The [inventory guide](INVENTORY.md#stationary-containers-and-initial-loot)
describes the startup checks. No registration is created automatically,
and no game installation is required at runtime.

The current limit is 256 registered slots per reset, with capacity 1–32
instances per slot including descendants. The full encoded contents must
fit 16 KiB. A known container square cannot also host a Ruzoid floor placement
until the complete object order for that square is known. Deposits and
withdrawals require a successful [contents request](protocol/packets/game-134-RequestItemsForContainer.md)
on this generation. The tick allows eight requests per second and checks
same-floor reach again before submitting a move. No line-of-sight or
locked-furniture model exists. Register only public storage.

Session W confirmed visible loot at spawn and transfers through the player
inventory. Early queries wait for publication. Up to eight nearby requests
may wait one second for movement into reach. Neither queue grants access.
Direct transfers and client cache behavior on reconnect are **UNVERIFIED**.
Ruzoid denies a transfer without a current disclosure. The server cannot
infer that the player closed a panel from a network timeout.

### PvP safety

The [safety button](protocol/packets/game-023-ChangeSafety.md) switches
protection off immediately and back on after two real seconds. Either
press starts a two-second lock. The server accepts at most four requests
per second and checks the previous flags and both timers before acting.
The owner's result also reaches observers after their introductions.
Late arrivals see the current protection and remaining timer.

The last 4,096 disconnected accounts with protection off retain that
flag until reconnect, eviction or server restart. A pending toggle does
not resume after a disconnect. No PvP damage, combat cooldown generation
or zone override is enabled. Countdown display and reconnect behavior
with stock clients remain **UNVERIFIED**.

### Factions

A primary character can create one faction per account in a world reset.
The server checks the authenticated owner, reserves a unique name, and
publishes the snapshot and founder chat only after the worker commits.
The directory holds up to 4,096 factions with at most 128 pending writes.
Each group supports up to 128 additional members within the 32 KiB snapshot
limit. Its founder can set a unique alphanumeric tag of one through four
UTF-16 code units and invite another online player. Both accounts must
stay connected until the [acceptance](protocol/packets/game-246-FactionAccept.md)
is submitted to the database worker. A disconnect cancels outstanding
offers. The worker persists accepted membership and tag changes before
any success is broadcast. On reconnect the server replays committed
rosters and restores the member's shared faction chat channel. Other
players see the roster without receiving group messages.

An owner may rename, remove an ordinary member, transfer ownership to
an online member or dissolve the group. A non-owner can leave. Each
revision compares the saved owner, title, tag and ordered roster before
committing. A transfer keeps the same chat and places the former owner
last among ordinary members. Removal revokes chat access at publication.
Group preferences apply to the current session and subsequent observer
introductions. The faction PvP flag does not implement combat.

Membership after reconnect, faction text delivery and the new
[source-derived operations](protocol/REGISTRY.md#runtime-routing)
remain **UNVERIFIED** on stock Ruzoid clients.

### Private support requests

The server creates the auxiliary `support_tickets` table on opening the
account database, including existing version 3 databases. It accepts
[new tickets](protocol/packets/game-255-AddTicket.md) and
[list requests](protocol/packets/game-257-ViewTickets.md) after the client
acknowledges its own `ConnectedPlayer`. Both operations use the account ID
from the session. The client cannot choose a different author or read
another account's tickets. Staff replies are unsupported.

The local policy limits each message to 2048 UTF-8 bytes and each account
to ten tickets. Exact repeats by the same account return the existing list,
including across reconnects. The creation packet has no unique request
token. At capacity the existing list is returned unchanged. Tickets remain
in the database across world changes. Protect the file and backups as
private correspondence.

The UDP owner coalesces refreshes and buffers up to four distinct new
messages per session while a request is pending. The database worker
handles at most one batch per second per session. A batch produces a
single refreshed list in ascending ticket ID order. A full worker queue
defers submission. Excess requests beyond the session buffer are ignored.

### Connection history

After `LoginQueueDone`, the server accepts `PlayerConnect` and sends
`ConnectedPlayer`. When the client acknowledges that reliable response,
the worker records the UDP peer address once for this admission. The ACK
confirms delivery at the transport layer. Registration, a correct password,
rejected joins and offline account commands create no history entries.
The migration leaves earlier registration addresses in `players.registered_ip`
and starts history empty. A new combination of account and address creates
one row. Subsequent admissions increment the counter in place, even within
the same second. The first timestamp stays fixed, and a clock rollback
cannot decrease the last timestamp. No automatic expiry is configured.

The read-only `player_ip_summary` view resolves the current login from
`players` by stable account ID and displays IPv4 in
dotted notation. Use a bound `:username` to see a player's addresses or
replace the filter with `WHERE ip = :address` to find accounts sharing one.

```sql
SELECT username, ip, connections,
       datetime(first_seen, 'unixepoch') AS first_seen_utc,
       datetime(last_seen, 'unixepoch') AS last_seen_utc
FROM player_ip_summary
WHERE username = :username
ORDER BY last_seen DESC;
```

For indexed lookups, query `player_ip_history` using either `player_id`
or the numeric `ip`. The table retains no individual entry timeline.
Restrict access to this information and its backups. Multiple players
can share one public IP.

## Spawn overrides

Append one or more `[[spawn]]` blocks to `server.toml` and restart.
Each block replaces a list of absolute tile coordinates in XYZ order.
A region-wide rule applies to every profession. A more specific rule wins
regardless of order. Unspecified lists keep their built-in defaults.

```toml
[[spawn]]
region = "Riverside, KY"
points = [[5739, 5258, 0], [5832, 5233, 0]]

[[spawn]]
region = "Riverside, KY"
profession = "doctor"
points = [[6658, 5247, 1]]
```

Regions are `Muldraugh, KY`, `West Point, KY`, `Rosewood, KY` and
`Riverside, KY`. The available spawn list keys are `unemployed`, `chef`
and `doctor`. These are configuration targets. The other professions use
the unemployed list for the selected region. Unknown and duplicate targets
fail startup.
Ruzoid accepts 1–64 positions per list,
X and Y from 0 to 65535, Z from -32 to 31, and at most 33024 encoded bytes
per region across all professions. These are local safety limits. The operator
must choose walkable positions. This stage does not load terrain or buildings.
The stock client takes each region description from its local map metadata.
It has no verified server override for that text.

## Transport boundary

The server answers status requests without allocating a session. Request 2
reserves a slot. The listener limits offline responses to 256 per second.
It maintains independent receive windows and retransmission timers per source
endpoint. A 20 ms timer drives retries and housekeeping. Handshake and fragment
deadlines are 10 seconds, keepalive runs every 5 seconds and data inactivity
expires a connection after 30 seconds. Local disconnect waits up to 2 seconds
for feedback. See [reliability experiments](protocol/packets/raknet-Data.md).

## Login boundary

The first game message must be one [method 1 Login](protocol/packets/game-001-Login.md).
Other methods are rejected. A pending check reserves both the canonical name
and a player slot. Successful authentication starts [world setup](protocol/packets/game-043-RequestData.md).
[Profile lookup](protocol/packets/game-004-LoadPlayerProfile.md) returns one living primary character
per account and reset ID, or an empty slot for the client editor.
The server grants immediate queue admission after the final empty slot.
It handles the [initial resources](protocol/packets/game-043-RequestData.md#initial-resources) and
[base terrain](protocol/packets/game-041-RequestZipList.md). Use a clean test profile with the
unmodified 42.23.0 client and Steam disabled.

For a new player, choose [supported clothing](../crates/server/src/wardrobe.rs).
The server checks all 25 professions and 97 traits against the
[editor rules](protocol/packets/game-005-CreatePlayer.md#editor-eligibility-and-starting-experience).
Some traits are granted automatically or unavailable under the default
multiplayer sleep settings. A profession does not unlock additional starter
items on the server. The server selects
the spawn from the configured list. It builds a version-253 save and commits
it to `characters` in SQLite before replying to `CreatePlayer`. Duplicate
requests cannot replace this record. On reconnect, the server restores
the same character, including its saved outfit, starting skills, recipes,
health and last saved position. Awards outside self-treatment, healing and combat damage
remain **UNVERIFIED**.

After [loading completes](protocol/packets/game-003-LoginQueueDone.md),
Ruzoid handles [PlayerConnect](protocol/packets/game-006-PlayerConnect.md)
and sends the [local player reply](protocol/packets/game-007-ConnectedPlayer.md).
The public option `ServerWelcomeMessage` carries `motd`. Never include
secrets in it. The stock client displayed the nonempty
[greeting](protocol/packets/game-269-InitPlayerChat.md) in chat on entry.

### World loop

The simulation task owns the active character map and clock. The UDP loop
submits an authenticated account ID, connection generation, saved position
and view width through a bounded FIFO. The queue holds two commands per
configured player. Each admission reserves room for its matching departure
before submitting a join. Even a disconnect before the next tick releases
the reservation. A stale departure cannot remove a newer connection.

The simulation wakes every 50 ms, consumes at most 256 commands per tick
and advances by measured monotonic time only while populated. A missed
deadline skips redundant wakeups. The clock does not scan idle characters.
UDP retransmissions and SQLite jobs run separately. On admission, a
one-shot reply supplies the clock snapshot for the local player.
Time starts at 09:00 on July 9, 1993 each process start. A game day lasts
90 active minutes. The clock resets on process restart. A separate
[climate snapshot](protocol/packets/game-191-ClimateManagerPacket.md)
sets light levels at entry using the active hour. The initial dry weather
model does not simulate changing weather or switches in buildings.

### Position checkpoints

After delivery of the local reply, each session can report its primary
character's [current tile](protocol/packets/game-013-PlayerUpdateReliable.md).
The network owner retains the latest report between timer passes. The
simulation checks the connection generation, world bounds and a travel
allowance measured with its own clock. Each character starts with three
tiles and earns 15 tiles per real second up to 30. Vertical travel also
consumes a separate allowance of one floor, replenished at two floors
per second. These are Ruzoid limits for walking. They do not validate
collisions, vehicles or terrain.

Changed positions are batched every five seconds and on departure. A
disconnect includes the most recent pending sample. The simulation retries
a saturated worker queue, holding back the same account's next profile
read until the final checkpoint is queued ahead of it. The SQLite worker
commits the batch in one transaction. Normal shutdown drains pending
positions. A crash or storage failure can lose changes since the last
successful commit. Idle players generate no periodic database writes.

### Nearby survivors

The tick publishes a survivor only after the client acknowledges its own
[ConnectedPlayer](protocol/packets/game-007-ConnectedPlayer.md). New neighbors
receive the authenticated name, current position, public appearance, clothing
and initial experience. The private save stays with its owner. A
[PlayerDataRequest](protocol/packets/game-015-PlayerDataRequest.md)
can refresh only a currently visible generation. Requests coalesce by
online ID, with one refresh per ID per second and one per viewer per pass.

The world indexes current positions in 128-tile cells. Visibility is directed.
Each observer's negotiated grid gives a horizontal half-width of 64 to 96
tiles. The tick checks nearby cells around old and new positions on movement.
Ordinary subscribers receive the latest validated on-foot report, including
stationary reports, through an independent cursor on one shared payload.
Moving out of range suppresses updates. The client expires the survivor
after five seconds of silence. A disconnect closes the publisher and
schedules [PlayerTimeout](protocol/packets/game-105-PlayerTimeout.md).

Each observer has a bounded control queue sized at twice the player limit.
Overflow closes that session. The UDP owner visits neighbors round-robin,
offering at most eight new messages per 20 ms pass while fewer than 20
datagrams are pending. A per-ID acknowledgment barrier keeps introductions,
movement and reliable unordered removal in sequence across channels. A reused
online ID cannot replace its former owner before the removal is acknowledged.

The spatial tests include 1,025 sessions in one cell. The relay test
uses 1,024 synthetic online IDs in 512 isolated pairs. Each observer
receives its neighbor's introduction and most recent sample after four
updates. One member of each pair then departs. Dense crowds still
require work proportional to the number of interested neighbors per update.
The stock game limit remains 128 admitted primary players. Transport tests
and simulated IDs measure separate parts of the server.

General combat, arbitrary container transfers and multi-vehicle simulation require additional world state. No special administrator visibility rules apply.
Unimplemented gameplay messages are ignored after loading and identified
by their numeric ID at trace level.

### Transport and player capacity

`auth.max_players` controls game slots. Valid legacy `max_connections`
entries are accepted with a migration warning and ignored. A full game
sends `ServerFull`. A full `auth.pending_handshakes` reserve returns RakNet
`14` before Login. Authenticated players no longer count against that
reserve. IP bans use RakNet `17`. The registration quota and attempt
limit apply to all clients sharing one IPv4 address.

The listener permits up to 256 offline requests per second, including
status pings and both open-connection requests. A pending session has
a cumulative 64 KiB input budget from Request 2 through authentication.
Each live transport owns a distinct [RakNet index](protocol/packets/raknet-10-ConnectionAccepted.md#multi-peer-transport-and-voice).
The server reuses released indices independently of database player IDs
and [game connection slots](protocol/packets/game-043-RequestData.md#capacity-and-identities).

### Loopback checks on 2026-12-22

The following Windows release runs used isolated databases, logging to
the console at warning level, and synthetic UDP endpoints. Timings
include the local driver and are specific to this machine.

| Workload | Observed result |
| --- | --- |
| 1024 pending connections, paced over 10.44 s, login timeout 90 s | 1024 simultaneous transports, indices 0–1023, 1024 ordered disabled-voice replies. The next endpoint received `14`. |
| Three ping rounds, eight disconnects and replacements, then a fourth round | 4096 of 4096 pongs. All eight released indices were reused. |
| 128 connected endpoints submitting Login together, registration enabled | All 128 received distinct game slots and complete initial settings in 2.86 s. The next Login received `ServerFull`. |
| 128 simultaneous profile requests after admission | All received the empty primary profile and immediate queue admission. |
| Batches of eight logins followed by 60 ping rounds | All 7680 probes received replies. SQLite held 128 distinct Argon2id verifiers and passed `quick_check`. |
| 128 new characters followed by 128 returning characters | All 256 received their local player reply. The 129th peer received `ServerFull` in both rounds. Each of the 128 IP rows counted exactly two visits, including the peer with a delayed and duplicated ACK. |

The login runs used `auth.max_players = 128` and raised the per-IP
attempt limit to 600 only in the isolated configuration. The transport
run used `auth.pending_handshakes = 1024` without submitting Login.
The historical 16-job queue admitted 17 of 128 simultaneous logins and,
in a separate run, only 39 of 128 simultaneous profile requests.
The regression tests hold the worker idle to check capacity independently
of hashing speed.

**UNVERIFIED** — sustained gameplay, public-network latency, long-running
memory use and simulation cost with 100 or more players. A thousand
pending transports do not establish a thousand playable characters.
