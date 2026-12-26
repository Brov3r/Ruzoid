# SyncPlayerStats

[Packet index](README.md#two-player-observations) · Game ID 27 · `86 00 1b` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 24 | 13–37 | 3 | R | 17244 | 31934 |

Reference: `PacketTypes.PacketType.SyncPlayerStats` and `SyncPlayerStatsPacket`. Observed sizes are samples, not protocol limits.

## Masked stat updates

The server supplies an i16 OnlineID followed by an i32 mask. Each set bit
selects a big-endian f32 from the [ordered statistics](game-168-PlayerStats.md#ordered-statistics),
in increasing bit order starting at bit zero. The size is nine bytes plus
four per selected field.

| Mask | Fields in transmission order | Bytes | Example |
| --- | --- | ---: | --- |
| `0x8` | Endurance | 13 | N17244 |
| `0xa1098` | Endurance, fatigue, hunger, pain, stress, thirst | 33 | N28883 |
| `0xa029a` | Boredom, endurance, fatigue, hunger, intoxication, stress, thirst | 37 | N31934 |

The codec accepts these three masks and the source-derived treatment
mask below. `SyncPlayerStatsPacket` treats
−1 as a special case, reading a nutrition block instead of iterating
over stat bits. Its declared client permission is `CanModifyBodyStats`.
The separate nutrition branch, other masks and requests from clients
remain **UNVERIFIED** on the wire.

## Action triggers

In `Fitness`, an exercise repetition can select endurance alone.
`IsoGameCharacter.Eat` selects mask `0xa1098` and also sends ID 28
mask 08. `DrinkFluid` selects `0xa029a` after consumption. None of these
changes can be authorized by a client-supplied stat value.

`ISApplyBandage.complete` calls `syncPlayerStats(character, 0x100)`
for a hemophobic survivor treating a part with positive bleeding time.
The call precedes the distinction between applying and removing a rag.
`LuaManager.syncPlayerStats` forwards that exact mask.
`SyncPlayerStatsPacket.write` and `parse` select bit 8, the idleness
float, for a 13-byte envelope. The script's reason for choosing idleness
while raising panic remains **UNVERIFIED**. Substituting panic at this
offset would change the wrong field.

After a committed qualifying action Ruzoid sends the saved idleness to
that owner alone, reliable unordered, together with the existing ordered
[full stats](game-168-PlayerStats.md#panic-after-self-treatment) containing
panic. There is no client acknowledgement. A failed operation emits
neither update. The exact `0x100` form remains **UNVERIFIED** in stock traffic.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
