# Project Zomboid compatibility target

The [2026-12-26 stock client check](SOLO.md) covers autonomous Ruzoid,
the expanded registry and persistent interactions on this build.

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

The expanded [catalog dictionary](packets/game-043-RequestData.md#independent-server-definitions)
was checked separately on 2026-12-26. The [stock client](SOLO.md#observations)
initialized the dictionary and entered the world on creation and restore.
This confirms the full 120-part setup. Individual item behaviors and
other combinations of scripts remain **UNVERIFIED**.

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
tests and the Ruzoid binary's server tests. It updates the SVGs and marked
README section only after both suites and all evidence checks succeed.
The [readiness checklist](../READINESS.md) links stock-client observations
and named server tests. Only successful client scenarios contribute to
the headline. A test alone cannot promote a row to Live. Keep the table
and its build version under review when changing the supported behavior.
Pull requests produce a preview artifact when the charts change. Pushes
and manual runs on `main` also commit changed output with the GitHub token.
Branch rules must permit the bot to push for automatic publication.

In a new protocol integration test, import `mod coverage;` and call
`coverage::record(body);` after verifying a sanitized fixture. Supply a
complete game envelope, an offline RakNet packet or a connected control
body. Record both directions when they use different IDs. Exclude synthetic
packets, fragments and negative cases. The collector stores only IDs and
counts each once, even when multiple variants pass. This measures codec
tests. The lower panel shows RakNet on the left and game handlers on
the right. Both RakNet views use the same test markers and cells.
Transport IDs and local prefixes never count toward game handling
or the stock-client scenario percentage.

The game grid uses one square per ID, from 0 to 305 in row
order including six nested PlayerHit types. Gray means no passing codec
test. Green indicates fixture evidence and blue indicates a source-derived
layout. Solid squares have an audited server path. Outlines have no such
path. The handler count includes partial forms and explicit refusals.

The generator reads the [Server column](REGISTRY.md#all-registry-entries)
and the first column of the [runtime table](REGISTRY.md#runtime-routing).
Keep one row per ID in the registry and link each source-derived route
once in the runtime table. When a captured fixture becomes available,
update its registry status and the runtime notes. The union counts one
route per ID even if both kinds of evidence exist. The separate RakNet
chart measures transport evidence.

For layouts derived from Build 42.23.0 field writers and receiving logic,
import `mod reference_support;` in the separate synthetic test. Call
`reference_support::record(id);` only after a complete positive example
passes. Test a nested strike through ID 152 before recording the nested ID.
Reference tests never call `coverage::record`. A passing captured test
takes precedence over a reference marker. For RakNet, update `raknet_used`
in [the catalog](coverage.toml) when a transport path changes. The
[native tests](../../crates/protocol/tests/reference_remote.rs) write separate
`native-<decimal ID>` markers after checking local notification prefixes.
Their blue outlines indicate offline binding tests only. They contribute
nothing to transport totals. A verified wire test takes precedence if both
markers are present. Two historical RakNet
cases use [stock client experiments](packets/README.md#message-coverage).

The [reference codec](../../crates/protocol/src/reference.rs) decodes
complete game envelopes into ordered typed fields, including count and
discriminator values. Encoding validates the same layout and field types.
The sender is explicit. Truncation, unknown branches, invalid flags, invalid
UTF and extra bytes fail closed. Local limits are 1 MiB per envelope and
65,536 fields. The live game dispatcher does not invoke this reference
decoder. Offline parsing runs no policy callbacks. The packet pages specify
unsupported conditional branches. Gameplay, authorization and delivery
still need separate evidence and implementation.

The [catalog](coverage.toml) records the size of the Build 42.23.0
`PacketTypes.PacketType` enum (306), all game labels and the
[RakNet evidence](packets/README.md#message-coverage).
Game keys are decimal and RakNet keys are hex. New tested IDs appear
automatically with numeric labels until a name is added. Recheck the
catalog against the reference build when changing the target version.

## Inventory checks on 2026-12-22 and 2026-12-23

Fresh client and official dedicated server logs for [T and U](packets/README.md#two-player-observations)
report Build 42.23.0 with Steam disabled. One stock client removed, dropped,
retrieved and wore a garment at T607 through T747. Those exchanges include
supplementary visual and hand updates. Ruzoid now emits both after removal.

Separately, two simulated local RakNet connections to Ruzoid used independent
characters. Both received the clothing and floor changes. Only one competing
claim obtained the belt. After restart both profile replies matched the saved
characters and positions. This verifies server behavior. The updated flow
with two unmodified clients on Ruzoid remains **UNVERIFIED**.

### One stock client on Ruzoid

On 2026-12-23 one unmodified Build 42.23.0 client joined a loopback
Ruzoid with Steam disabled. A new survivor removed a bucket hat, dropped
it, picked it up and wore it again. Dropping the worn hat from the menu
produced a separate successful removal and drop. The client displayed
the changes and SQLite retained the same instance throughout.

For a restart check, an empty schoolbag generated by the protocol library
was placed on the same square in the isolated test database while the
server was stopped. No starter item was issued. The first restart loaded
both rows but showed an empty Ground panel. After scheduling placements
on publication, the tester confirmed both items on the square, picked
them up and wore both. The server recorded a later direct pickup of the
hat from the floor into the worn bag, followed by bag to inventory and
wear. The saved character decoded to seven root items and one child during
the deposit and eight worn root items afterward. The floor was empty.
The version-253 round trip was byte-identical and SQLite quick_check passed.

Dragging a worn item directly into the bag stalled in that build.
The subsequent fix stages release and transfer together. The fix, hand
selection, nested bags and recovery of a filled bag on a stock client
remain **UNVERIFIED** in game. These observations use the UI, transaction
logs and isolated saves. They add no fixture coverage.

## Storage yard checks on Ruzoid

Sessions V and W used an unmodified 42.23.0 client with Steam disabled.
W confirmed visible loot on entry and transfers through player inventory.
Direct storage transfers, drops to the floor and picking up a south-facing
small chest failed in W. Replay tests cover those requests after the fixes.
The client also rejected conflicting skirt and shorts layers. Acceptance of
the corrected visuals, direct transfers, [furniture moves](../CARTONS.md)
and two-player persistence remains **UNVERIFIED**.
