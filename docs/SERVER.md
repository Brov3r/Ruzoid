# Running Ruzoid

Run from the desired working directory. On first startup the executable
creates `server.toml` from the embedded [template](../server.example.toml)
and reads it immediately. Subsequent starts preserve existing settings and
comments. Keep the local file private and out of version control.

## Standalone startup

```powershell
cargo run -p server
```

For deployment, build with `cargo build --release -p server` and run the
resulting `server.exe` from a writable directory. A fresh server needs only
the executable. Rust prepares the supported starting wardrobe, the four
regions, time settings and shared network messages before opening the
socket. Startup never reads game installations, captures or game saves.

Keep `server.toml` and the SQLite database together when moving a world.
The `world_state` row stores a random seed and a creation timestamp. The
reset ID, emergency station and poisonous foods stay stable across restarts.
Character saves use item IDs assigned by this server. Profiles produced
during earlier experiments with a different item ordering are incompatible.
Use a fresh development database for the first standalone run.

The INFO startup summary identifies the Ruzoid and game versions, mode,
name, endpoint, player limit, world transfer sizes, password protection,
registration, deadlines and log thresholds. It never includes secrets.

The process listens until Ctrl+C. On shutdown it sends one ordered disconnect
to established peers and drains the logging workers.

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
| `banned_ips` | [] | IPv4 addresses refused during offline admission. |
| `password` | empty | Server transport password. Up to 71 UTF-8 bytes. Empty permits a passwordless transport. |
| `rcon.password` | empty | Separate administration secret reserved for RCON. There is no RCON listener yet. |
| `database` | data/players.sqlite3 | SQLite file relative to the working directory or absolute. |
| `auth.max_players` | 32 | Concurrent player slots including pending checks, 1–128. |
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
computes the [Build 42 transport value](protocol/RELIABILITY.md) once before
starting Tokio. It is replayable on the wire. Keep the listener on a trusted
network. Encryption, public Internet hardening and NAT traversal are outside
the tested profile.

Each log destination accepts `off`, `error`, `warn`, `info`, `debug` or
`trace`. Disabled outputs start no writer. Severity filtering occurs before
formatting and the global threshold skips events disabled on both outputs.
Lifecycle events use info, recoverable packet warnings are rate limited,
and session diagnostics use debug. The file writer keeps the existing
10 MiB rotation, ten active files per ZIP and 50-archive retention policy.

## Account storage

Startup initializes or migrates SQLite schema version 2 before opening UDP.
Account commands share the database with a running server. They use console
logging only, leaving the server's file rotation lock untouched. For `create`
and `verify`, pipe one UTF-8 password via standard input from a trusted source.
Never pass a password as a command-line argument.

| Command | Operation |
| --- | --- |
| `server account create NAME` | Create a password account for the game, including when registration is closed. |
| `server account verify NAME` | Check a password locally. Upgrade a version 1 verifier only after proving the original password. |
| `server account ban NAME [REASON]` | Deny future logins for this name, including unregistered names. The optional reason is public. |
| `server account unban NAME` | Remove an existing name ban. |

New names require 2–32 UTF-16 code units. Uniqueness and bans use Unicode
lowercase keys. Login requires the stored spelling. Only the local command
can provision `admin`. This name confers no administrative privileges.
Bans apply on the next login. They do not evict an active connection.
A public ban reason may use up to 256 UTF-8 bytes without control characters
or `#`. For example, `server account ban Tester "Rule violation"`.

A local password may contain 1–1,024 UTF-8 bytes without line breaks or NUL.
The CLI derives the [Build 42 credential](protocol/AUTHENTICATION.md).
Server storage uses Argon2id with 19 MiB, two passes, one lane and a random
16-byte salt per account, following the [OWASP password storage guidance](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html).
The database stores the salted verifier, account name, last successful login
time and registration IPv4 address for online accounts. Protect database
files and backups. The credential sent by the game is replayable.

Legacy accounts stay reserved until a successful local `verify` converts
them. A migration collision between case variants stops startup without
discarding the original records. SQLite and hashing run on one blocking
worker fed by a bounded queue of 16 requests. The UDP loop continues
servicing other peers and retransmissions during password checks.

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
and `doctor`. These are configuration targets. Character creation currently
supports only `base:unemployed`. Unknown and duplicate targets fail startup.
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
for feedback. See [reliability experiments](protocol/RELIABILITY.md).

## Login boundary

The first game message must be one [method 1 Login](protocol/AUTHENTICATION.md).
Other methods are rejected. A pending check reserves both the canonical name
and a player slot. Successful authentication starts [world setup](protocol/WORLD.md).
[Profile lookup](protocol/PROFILE.md) returns one living primary character
per account and reset ID, or an empty slot for the client editor.
The server grants immediate queue admission after the final empty slot.
It handles the [initial resources](protocol/LOADING.md) and
[base terrain](protocol/TERRAIN.md). Use a clean test profile with the
unmodified 42.23.0 client and Steam disabled.

For a new player, choose the unemployed profession without traits and
[supported clothing](../crates/server/src/wardrobe.rs). The server selects
the spawn from the configured list. It builds a version-253 save and commits
it to `characters` in SQLite before replying to `CreatePlayer`. Duplicate
requests cannot replace this record. On reconnect, the server restores
the same character, including its initial outfit and position.

The current implementation acknowledges `LoginQueueDone` and closes the
connection at the next gameplay request. `PlayerConnect`, ongoing simulation
and later changes to the save are outside this stage. `motd` is sent as
`ServerWelcomeMessage` with the public options. Display in chat needs the
later connected state. Never include secrets in that message.

`auth.max_players` is the only player capacity setting. Valid old
`max_connections` entries are accepted with a migration warning and ignored.
A full game sends `ServerFull`. Authenticated players do not consume the
internal allowance of 256 unfinished handshakes. Exhausting that temporary
memory budget can still trigger RakNet `14`. IP bans use the earlier RakNet refusal `17`. The registration
quota is a local policy for no-Steam and includes clients sharing one IP.
