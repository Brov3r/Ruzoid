# Password admission on Build 42.23.0

## Evidence and scope

The [two no-Steam joins](LOGIN.md) carry `86 00 01` with three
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
* `network/PacketTypes` assigns the ordinal, and
  `network/packets/service/AccessDeniedPacket` specifies reliable unordered
  delivery of one UTF string. The client splits the string at `##` for
  localization. The reference disconnects after sending the denial.

## Reference denial keys

| Condition | Reason text |
| --- | --- |
| Different game version | `ClientVersionMismatch##client##server` |
| Unsupported authentication type | `WrongAuthenticationMethod` |
| Invalid name or case collision | `InvalidUsername` |
| Disallowed non-ASCII name | `NonAsciiCharacters` |
| Missing password | `UserPasswordRequired` |
| Wrong password | `InvalidUsernamePassword` |
| Unlisted user when registration is closed | `UnknownUsername` |
| No login permission | `Banned` or `BannedReason##reason` |
| Account already online | `AlreadyConnected` |
| No player slot | `ServerFull` |
| Excessive measured latency | `Ping` |
| Account limit | `MaxAccountsReached` |
| Overload | `Server is too busy.` |
| Other failure | `AccessDenied` |

The table is derived from the reference code. Individual translations and
failure precedence beyond tested cases remain **UNVERIFIED**. The official
per-user account cap depends on Steam identity. An IP cap on a no-Steam
server would be a separate local policy. Steam, cooperative hosting and
second-factor packets are not established by the two joins.

## Local reference measurements

On 2026-12-21 the unmodified dedicated server reported 42.23.0, Steam
disabled, UDP port 16261 bound to 127.0.0.1. A local peer submitted method
1 requests with a wrong version, invalid name and missing password. A
disposable account registered with a generated credential received the
first region. A fresh request using the same account with a different
synthetic credential received `InvalidUsernamePassword`.

All four replies used `40` (reliable unordered), `86 00 66`, a BE16 UTF-8
byte count and the reason, with no trailing bytes. The local peer extracted
only the four refusal bodies. See the [fixtures](../../crates/protocol/tests/fixtures/README.md).
The two original joins both contain a 60-byte bcrypt 2a credential with
cost 12 and the fixed salt from `PZcrypt`. An isolated call to the installed
Java classes confirmed an empty output for an empty password and the
synthetic login vector used by the local account tests. The legacy digest
is MD5. It is used only when converting a locally supplied password to
the format expected by this game version.

## Ruzoid policy

Treat a type 1 credential as the password equivalent for verification
against Argon2id. Never accept a cleartext password over UDP. A name match
alone grants no access. Reserve the normalized name and player slot while
the database worker checks credentials. Deny game packets before admission
except for one Login. Defer the ordered disconnect until positive receipt
of the denial or a bounded wait. Successful admission retains the account
identity until disconnection and stops before the first region. No world
sample is replayed. User bans and case collisions use Unicode lowercase
keys. Reserve `admin` for local creation. The original game's word filter,
Steam exceptions and administrative role bypasses are **UNVERIFIED**.

## Stock client against Ruzoid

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

Ruzoid caps pending worker requests at 16 and retains at most 1,024
source counters. The latency policy uses smoothed transport RTT when
available, otherwise the time from acceptance to client confirmation.
Player admission and transport capacity are independent. Delivery feedback
for a refusal has a 1.5 second deadline. Changes to a ban take effect on
the next check. These thresholds are local choices.
