# Project Zomboid compatibility target

The initial reference version is **Build 42.23.0** for both the unmodified client
and the official dedicated server. Historical runs verified [transport acceptance](packets/README.md#live-transport-evidence),
[Login responses](packets/game-001-Login.md) and [queue admission](packets/game-002-LoginQueueRequest.md) for both
roster variants using isolated samples.

| Evidence checked on 2026-12-21 | Observed value |
| --- | --- |
| Client startup, `Zomboid/console.txt` dated 2026-12-21 | `42.23.0` |
| Server startup, `Zomboid/server-console.txt` dated 2026-12-15 | `42.23.0` |
| Read-only reference, `.decompiled/zombie/core/Core.java`, `gameVersion` | `42.23.0` |
| Local Steam client manifest, app 108600 | Build ID `27379912` |
| Local Steam dedicated server manifest, app 380870 | Build ID `27379959` |

Steam build IDs identify separate applications. Compare each ID to its own
baseline. Before a reference run, check both current startup versions. Stop and
report a mismatch before deriving protocol behavior from another version.

The [two official joins](packets/README.md) used isolated profiles on 2026-12-21.
All four fresh logs report 42.23.0 and no Steam. The older client log names
Avrix Loader and is used only for version identification. The synthetic
loopback smoke test is excluded from game protocol evidence.

[Password admission](packets/game-001-Login.md) was verified with the stock client
and isolated account data on this build.

[World setup](packets/game-043-RequestData.md) leads into [profile and queue handling](packets/game-004-LoadPlayerProfile.md),
[resource loading](packets/game-043-RequestData.md#initial-resources), [terrain](packets/game-041-RequestZipList.md) and, for an empty
account, [an editor request](packets/game-005-CreatePlayer.md) and [initial save](packets/game-005-CreatePlayer.md#server-reply).
The [standalone checks](packets/game-004-LoadPlayerProfile.md#standalone-rust-verification-on-2026-12-22)
reached the same entry request with a new and a restored character.

The [PlayerConnect request](packets/game-006-PlayerConnect.md) identifies the local slot
and grid width. Ruzoid initializes the [server channel](packets/game-269-InitPlayerChat.md) before
sending [ConnectedPlayer](packets/game-007-ConnectedPlayer.md) for the local survivor. The
[first connection plan](FIRST_CONNECTION.md) separates packet-level
checks from evidence observed in the client.

The [stock client check](packets/game-007-ConnectedPlayer.md#stock-client-verification)
on 2026-12-22 confirmed entry, chat initialization, initial lighting and
restoring a changed position after restarting the client and Ruzoid.

Two simultaneous 42.23.0 no-Steam clients on the reference server
confirmed the [remote survivor layout](packets/game-007-ConnectedPlayer.md),
[motion relay](packets/game-013-PlayerUpdateReliable.md),
[identity requests](packets/game-015-PlayerDataRequest.md) and
[departure](packets/game-105-PlayerTimeout.md) on 2026-12-22.

On the same day [two stock clients on Ruzoid](packets/game-007-ConnectedPlayer.md#two-stock-clients-on-ruzoid)
confirmed mutual visibility, on-foot movement, both departures and
reconnection to the same online ID with the saved position.

**UNVERIFIED** — Steam mode, second-factor login and sustained multiplayer
gameplay with the current server.

## README packet coverage

The [packet index](packets/README.md) links one page per ID. Document both
directions and all verified variants on that page before extending coverage.

Run `python .github/scripts/packet_coverage.py` from the repository root
with Python 3.11+ and stable Rust. The script runs the protocol integration
tests and updates both SVGs and the marked README section on success.
Pull requests produce a preview artifact when the charts change. Pushes
and manual runs on `main` also commit changed output with the GitHub token.
Branch rules must permit the bot to push for automatic publication.

In a new protocol integration test, import `mod coverage;` and call
`coverage::record(body);` after verifying a sanitized fixture. Supply a
complete game envelope, an offline RakNet packet or a connected control
body. Record both directions when they use different IDs. Exclude synthetic
packets, fragments and negative cases. The collector stores only IDs and
counts each once, even when multiple variants pass. This measures codec
tests, not live gameplay.

The [catalog](coverage.toml) records the size of the Build 42.23.0
`PacketTypes.PacketType` enum (306), selected labels and the
[RakNet evidence](packets/README.md#message-coverage).
Game keys are decimal and RakNet keys are hex. New tested IDs appear
automatically with numeric labels until a name is added. Recheck the
catalog against the reference build when changing the target version.
