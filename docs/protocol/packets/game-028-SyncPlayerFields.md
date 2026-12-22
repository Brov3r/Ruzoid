# SyncPlayerFields

[Packet index](README.md#two-player-observations) · Game ID 28 · `86 00 1c` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 24 | 18–146 | 4 | R | 9226 | 31328 |

Reference: `PacketTypes.PacketType.SyncPlayerFields` and `SyncPlayerFieldsPacket`. Observed sizes are samples, not protocol limits.

## Selected player fields

After an i16 OnlineID, a byte selects fields in increasing bit order.
All numbers use big endian. Lists and maps start with i32 counts. UTF
keys have a nonnegative i16 byte length.

| Mask | Bytes | Selected fields | Example |
| --- | ---: | --- | --- |
| `07` | 18 | Empty recipe, trait and already-read book lists | N9226 |
| `08` | 44 | The 38 [main body fields](game-168-PlayerStats.md#main-body-fields) bytes | N28883 |
| `20` | 118 | Fitness with one exercise | N17244 |
| `20` | 146 | Fitness with two exercises | N22850 |

`Fitness.save` serializes exercise state independently of the
[XP map](game-172-PlayerXp.md). Its five collections in order are
stiffness increase (UTF to f32), stiffness timer (UTF to i32), regularity
(UTF to f32), body parts scheduled for stiffness (UTF list), and exercise
timer (UTF to i64). The observed counts are 3, 3, 1, 0, 1 and 3, 3, 2, 0, 2.
Exercise timers in fixtures are synthetic. Other mask combinations, reading
state, craft history and nonempty lists remain **UNVERIFIED**.

The reference class assigns bit `10` hex to a reading boolean and
`40` hex to craft history. The latter uses a count followed by a UTF
craft key, i32 craft count and f64 last craft time per entry. These
source-only branches are excluded from the observed codec.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
