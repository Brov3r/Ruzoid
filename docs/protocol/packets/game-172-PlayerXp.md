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

After acknowledgement of the local [ConnectedPlayer](game-007-ConnectedPlayer.md),
Ruzoid sends one reliable ordered channel 11 snapshot to the owner. Its
source is the verified XP section of the [stored character](game-005-CreatePlayer.md#editor-eligibility-and-starting-experience).
The receiving `PlayerXpPacket.parse` reloads the XP record for a living
player without a direct response. The one-second
[owner update](game-168-PlayerStats.md#current-owner-updates) uses the current
committed XP section, preserving earned Doctor experience and all traits.
**UNVERIFIED** on stock traffic are this initial
send timing and the live award rules.

## First aid experience

`ISApplyBandage.complete` awards five base Doctor points for a positive
bandage life when the body part still allows bandage experience.
`GameServer.addXp` enables the normal multiplier. `IsoGameCharacter.XP.AddXP`
applies the descriptor's training factor (0.25, 1, 1.33 or 1.66 for boost
0, 1, 2 or at least 3) and Fast Learner (1.3) or Slow Learner (0.7).
Doctor belongs to Survivalist. Crafty and Pacifist do not affect it.
The default global multiplier is one. An untrained survivor gains 1.25 XP.
The [N14606 record](../../../crates/protocol/tests/fixtures/vitals/172-n14606.bin)
contains exactly 1.25 Doctor XP without a corresponding level entry.
N14602 records a dressing. Their proximity supports the calculation,
although it cannot establish the exact cause of the award.

The supported [self-treatment](game-122-NetTimedAction.md#applying-a-rag-to-oneself)
can award once per injured hand, forearm or
[foot](game-175-PlayerSteppedOnGlass.md). Even six maximum awards
cannot cross the first 75-point threshold from an exact starting level.
Ruzoid recomputes these grants from the spent bandage XP gate on each
eligible wound when checking a save. `BodyPart.setBandaged(false)` does
not reopen that gate. [Removing a clean rag](game-167-PlayerDamage.md#uncovering-a-window-injury)
preserves the earned points without issuing another XP snapshot. Applying
another rag to the same part cannot earn more points. Other skills, levels,
recipes and multipliers must match the original grants. An application
queues one private ordered channel 11 snapshot. Live timing on Ruzoid
remains **UNVERIFIED**.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
