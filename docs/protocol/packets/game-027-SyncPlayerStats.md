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

The codec accepts these three masks. `SyncPlayerStatsPacket` treats
−1 as a special case, reading a nutrition block instead of iterating
over stat bits. Its declared client permission is `CanModifyBodyStats`.
The separate nutrition branch, other masks and requests from clients
remain **UNVERIFIED** on the wire.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
