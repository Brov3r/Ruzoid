# PlayerXp

[Packet index](README.md#two-player-observations) · Game ID 172 · `86 00 ac` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 693 | 87–128 | 5 | RO-11 | 461 | 17060 |
| N | Server | 1352 | 113–165 | 5 | RO-11 | 33 | 47959 |

Reference: `PacketTypes.PacketType.PlayerXp` and `PlayerXpPacket`. Observed sizes are samples, not protocol limits.

## Experience and levels

The complete envelope starts with `86 00 ac` and an i16 OnlineID.
`PlayerXpPacket` uses the version-253 XP record also found in
[ConnectedPlayer](game-007-ConnectedPlayer.md#remote-survivor).
The fields below use big endian. A UTF string has a nonnegative i16
byte count and UTF-8 content.

| Order | Field |
| --- | --- |
| 1 | i32 trait count, then UTF resource identifiers |
| 2 | f32 total XP, i32 overall level and i32 previous level |
| 3 | i32 XP entry count, then UTF perk ID and f32 XP for each |
| 4 | i32 level entry count, then UTF perk ID and i32 level for each |
| 5 | i32 multiplier count, zero |

The snapshot has separate XP and level collections. Their keys and order
can differ. `IsoGameCharacter.XP.save` confirms the boundaries. All three
overall values were zero throughout M and N.

| Example | Bytes | Traits | XP entries | Level entries |
| --- | ---: | ---: | ---: | ---: |
| M461 | 87 | 0 | 2 | 2 |
| M8112 | 98 | 0 | 3 | 2 |
| M10594 | 102 | 0 | 3 | 2 |
| N38 | 113 | 0 | 4 | 2 |
| N33 | 128 | 0 | 5 | 2 |
| N14606 | 140 | 0 | 6 | 2 |
| N24398 | 150 | 1 | 6 | 2 |
| N45489 | 165 | 1 | 6 | 3 |

N24398 changes a trait and a Fitness level. N45489 changes Sprinting XP
and its level. A snapshot identifies the state observed at receipt.
The exact cause of a skill award remains **UNVERIFIED**. Neither
[SyncPerks](game-209-SyncPerks.md) nor a client-supplied snapshot grants
experience. The server owns progression. Nonempty multipliers and the
client-to-server form remain **UNVERIFIED**.

The ordinary [owner update](game-168-PlayerStats.md#reference-synchronization-cadence)
is periodic even when no level changes. `PlayerXpPacket` names the
privileged capability `CanModifyPlayerStatsInThePlayerStatsUI`. Its
receiver checks the referenced online player and skips dead characters.
Ordinary players must never use client ID 172 to replace their XP.
The [observer level report](game-209-SyncPerks.md#observer-relay) only
contains three integer levels.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
