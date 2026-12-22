# Login

[Packet index](README.md) · Game ID 1 · `86 00 01` · **Client → server**

Submit the game version and account credential after transport acceptance.

The client sends Login alongside [New incoming connection](raknet-13-NewIncomingConnection.md) and [Voice request](raknet-2c-VoiceRequest.md).
The server checks the version before account admission. On success it starts
[SpawnRegion](game-117-SpawnRegion.md) and [ConnectionDetails](game-043-RequestData.md). On failure it can send [AccessDenied](game-102-AccessDenied.md).

## Client Login

A8 and B11 each put this 86-byte message in the third ordered record on
channel zero, order index 2, starting at UDP payload offset 133.

| Offset | Captured size | Field |
| --- | ---: | --- |
| 0 | 3 | `86 00 01` |
| 3 | 2 + 6 | Username |
| 11 | 2 + 60 | Private credential string |
| 73 | 2 + 7 | Client version `42.23.0` |
| 82 | 4 | Authentication type `1` |

The positions above describe the samples. Read the lengths instead of
assuming a fixed username width. The reference trims leading and trailing
characters through U+0020. The official server checks the version and
consults its account database. Neither successful trace contains an
AccessDenied message. See [password admission](#evidence-and-scope) for
the credential format, server-side checks and [four captured denials](game-102-AccessDenied.md).
Never persist an unprotected credential, log the strings or copy the
raw Login to a fixture.

## Server response

No separate game Login success ordinal occurs in either trace. Before the
first game response there is a voice control reply in A19/B21. It belongs to
the separate `2c` request. The game response consists of reliable unordered
messages. RakNet ACKs and latency probes continue independently.

| Frames A | Frames B | Message | Bytes including game prefix |
| --- | --- | --- | ---: |
| 21–33 | 23–35 | SpawnRegion 1 | 16,778 |
| 34–46 | 36–48 | SpawnRegion 2 | 16,718 |
| 47–59 | 50–61 | SpawnRegion 3 | 16,714 |
| 60–72 | 62–74 | SpawnRegion 4 | 16,778 |
| 73–204 | 76–206 | RequestData for ConnectionDetails | 130 × 1,041 and 1 × 290 |
| 206 | 208 | Client's short RequestData message | 5 |

## Evidence and scope

The [two no-Steam joins](README.md#evidence-and-units) carry `86 00 01` with three
signed-length UTF-8 fields and a big-endian i32 method. Offsets depend on
the string lengths. The client sends a credential, distinct from both the
RakNet server password and any RCON secret. Keep the entire Login private.

Read-only reference checks under `.decompiled/zombie/` establish these rules.

* `network/packets/connection/LoginPacket` trims each received string through
  U+0020. Version rejection precedes authorization. Successful admission hands
  the connection to the world setup code. Neither capture shows a separate
  success ordinal. The next phase begins with the region tables.
* `network/Account`, `network/ConnectionManager`, `network/ServerWorldDatabase`
  and `core/secure/PZcrypt` show the difference between typing a password
  and reusing a saved credential. For method 1 the client applies its legacy
  digest to a nonempty password, writes the 16 bytes as lowercase hexadecimal
  and applies the fixed bcrypt transform used by this build. The empty
  password takes the empty-string path before bcrypt. A saved value is
  already transformed. The result is a replayable secret. Never store it
  directly or use a client-supplied cost for a server hash operation.
* `ServerWorldDatabase` checks ASCII policy, name rules, bans, password,
  registered authentication method and registration policy. The reference
  checks 2 through 32 UTF-16 code units, forbids NUL and the punctuation
  `; @ $ , \ / . ' ? "` and reserves the prefix `admin` except for the
  exact administrator name. The reference word filter depends on game data.
  `LoginPacket` also checks duplicate players, slots, case collisions and
  the optional latency limit before passing control to world setup.

The two original joins both contain a 60-byte bcrypt 2a credential with
cost 12 and the fixed salt from `PZcrypt`. An isolated call to the installed
Java classes confirmed an empty output for an empty password and the
synthetic login vector used by the local account tests. The legacy digest
is MD5. It is used only when converting a locally supplied password to
the format expected by this game version.

### Local password conversion and storage

The offline `account create` and `account verify` commands must derive the
same credential as the stock client. They encode the 16 MD5 bytes as 32
lowercase hexadecimal digits, including leading zeroes, then apply the
Build 42 bcrypt transform. Online Login already carries the resulting
credential. Both paths use Argon2id with a fresh random salt for each new
stored verifier. Neither the intermediate digest nor the replayable bcrypt
credential belongs in SQLite or logs.

CodeQL finding `rust/weak-sensitive-data-hashing` in `accounts::credential`
is a compatibility exception for this specific conversion. Changing the
digest would break sign-in for locally provisioned accounts. Revisit this
exception when the target client's credential format changes. The
`game_account` test checks the wire value and stored algorithm, and
`account_lifecycle` checks that equal inputs produce distinct verifiers.
Keep scanning enabled for other uses. The protocol still exposes a
replayable credential on unencrypted networks.

## Ruzoid policy

Treat a type 1 credential as the password equivalent for verification
against Argon2id. Never accept a cleartext password over UDP. A name match
alone grants no access. Reserve the normalized name and player slot while
the database worker checks credentials. Deny game packets before admission
except for one Login. Defer the ordered disconnect until positive receipt
of the denial or a bounded wait. Successful admission retains the account
identity until disconnection and starts [world setup](game-043-RequestData.md). The same
identity selects the [stored character](game-004-LoadPlayerProfile.md#persistent-admission)
for [PlayerConnect](game-006-PlayerConnect.md). Ruzoid records a visit only after
the transport acknowledges the [local player reply](game-007-ConnectedPlayer.md).

User bans and case collisions use Unicode lowercase keys.
Reserve `admin` for local creation. The original game's word filter,
Steam exceptions and administrative role bypasses are **UNVERIFIED**.

## Stock client against the early admission-only server

An isolated Build 42.23.0 graphical client reported `ZNetNoSteam64` and
used its normal saved test account on IPv4 loopback. The server had eight
transport slots and two player slots. Local observations on 2026-12-21
were made from both logs and the game window.

| Time | Result |
| --- | --- |
| 23:53:36 | First Login created player 1. SQLite held an Argon2id verifier. The CLI verified the original synthetic password. |
| 23:54:33 | The client displayed the configured ban explanation. |
| 23:54:52 | A different synthetic verifier in the isolated database produced the localized wrong-name-or-password message. |
| 23:55:34 | With both slots held by local test peers, the client displayed the localized server-full message. |
| 23:56:07 | After restoring the original verifier and releasing both slots, Login returned player 1 without registering again. |

While that account was active a separate synthetic peer received
`AlreadyConnected`. Other local tests confirmed `WrongAuthenticationMethod`,
`InvalidUsername`, `ClientVersionMismatch` and `UserPasswordRequired`.
The graphical client remained on its connecting screen after successful
authentication, awaiting world setup. It was stopped from the game menu.
The native client did not receive any region or character data in these runs.

The current SQLite worker queue has `auth.max_players` positions shared
by logins, profile operations and visit records. Ruzoid retains at most
1,024 source counters. The latency policy uses smoothed transport RTT when
available, otherwise the time from acceptance to client confirmation.
Player admission and transport capacity are independent. Delivery feedback
for a refusal has a 1.5 second deadline. Changes to a ban take effect on
the next check. These thresholds are local choices.

## Next client request

| Milestone | A | B |
| --- | --- | --- |
| Server logs sending connection details | 22:10:52.186 | 22:16:56.966 |
| Client logs receiving connection details | 22:10:52.216 | 22:16:56.996 |
| First profile request relative to Login | +33.449 s | +14.013 s |
| Slot 0 request `86 00 04 00` | 304 | 236 |
| Slot 0 response | 306, absent | 238–240, present |
| Slot 1 request `86 00 04 01` | absent | 242 |
| Slot 1 response | absent | 244, absent |
| LoginQueueRequest | 316 | 246 |

Cross-checks under `.decompiled/zombie/` include `network/PacketTypes.java`,
`core/network/ByteBufferReader.java`, `network/packets/connection/LoginPacket.java`,
`network/GameServer.java` (`receiveClientConnect`), `network/ConnectionDetails.java`,
`characters/Role.java`, `network/packets/RequestDataPacket.java`,
`network/RequestDataManager.java`, `gameStates/ConnectToServerState.java`
and `network/packets/connection/LoadPlayerProfilePacket.java`.

## Verification on 2026-12-21

The in-memory Rust codec check processed 138 complete messages from each
reference join, from Login through the first profile request. All 270 server
responses matched the captured game envelopes byte for byte after decoding
and re-encoding. Only the envelope boundaries and metadata are interpreted.

The stock Build 42.23.0 client used the isolated no-Steam profile against
Ruzoid on IPv4 loopback port 16261. Local timestamps are from the client
connection log, console and Ruzoid log. No official server was involved.

| Time | Source | Milestone |
| --- | --- | --- |
| 22:58:17.034 | Client | RakNet connection accepted |
| 22:58:17.037 | Client | Sent Login |
| 22:58:17.039 | Ruzoid | Validated the open test Login format |
| 22:58:17.378 | Ruzoid | Finished 135 game messages in 179 data datagrams |
| 22:58:17.395 | Client | Received ConnectionDetails, reported 361 ms since transport acceptance |
| 22:58:17.428 | Client | Moved from CheckMods to Finish |
| 22:58:32.703 | Client | `connect-state-finish` with `lua-connected` |
| 22:58:32.711 | Ruzoid | Received slot-zero LoadPlayerProfile, acknowledged the datagram and exited successfully |
| 22:58:42.722 | Client | Reported connection loss after process exit |

This historical run used a private snapshot and ended at the profile
lookup. The [persistent server](../../SERVER.md) now authenticates the
account, generates [world settings](game-043-RequestData.md) and answers the profile
request from SQLite. See [the standalone checks](game-004-LoadPlayerProfile.md#standalone-rust-verification-on-2026-12-22)
for character creation and restoration through the subsequent
[PlayerConnect request](game-006-PlayerConnect.md). The [voice experiments](README.md#multi-peer-transport-and-voice)
cover the separate channel control messages.

[Fixture tests](../../../crates/protocol/tests/login.rs) · [Reference joins](README.md#evidence-and-units)
