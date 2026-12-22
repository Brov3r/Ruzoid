# PlayerStats

[Packet index](README.md#two-player-observations) · Game ID 168 · `86 00 a8` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 693 | 163 | 1 | RO-12 | 461 | 17060 |
| N | Server | 1352 | 163 | 1 | RO-12 | 33 | 47959 |

Reference: `PacketTypes.PacketType.PlayerStats` and `PlayerStatsPacket`. Observed sizes are samples, not protocol limits.

## Ordered statistics

N33 and M461 contain an i16 OnlineID followed by 30 big-endian f32
values and the 38-byte main body block. The first 24 floats follow
`CharacterStat.ORDERED_STATS`. [SyncPlayerStats](game-027-SyncPlayerStats.md)
uses this same order for bit selection.

| Indices | Values |
| --- | --- |
| 0–5 | Anger, boredom, discomfort, endurance, fatigue, fitness |
| 6–11 | Food sickness, hunger, idleness, intoxication, morale, nicotine withdrawal |
| 12–17 | Pain, panic, poison, sanity, sickness, stress |
| 18–23 | Temperature, thirst, unhappiness, wetness, zombie fever, zombie infection |
| 24–28 | Calories, proteins, lipids, carbohydrates, weight |
| 29 | Time since last smoke |

## Main body fields

`BodyDamage.saveMainFields` writes f32 cold susceptibility, a one-byte
has-cold flag, f32 cold strength, i32 time to sneeze or cough, a one-byte
reduce-fake-infection flag and six f32 values. These last six are the
health-from-food timer, pain reduction, cold reduction, infection time,
infection mortality duration and cold damage stage. The same layout
occurs in [PlayerDamage](game-167-PlayerDamage.md) and
[SyncPlayerFields](game-028-SyncPlayerFields.md).

## Reference synchronization cadence

`NetworkPlayerManager.update` schedules three groups.
`NetworkPlayerAI` requires a fully connected owner and excludes delayed
disconnects. The table gives timer periods and observed reliable ordered
channels. The median intervals in N agree with each period after grouping
copies up to 200 ms from the first record of each batch.

| Interval | Owner update | Channel |
| ---: | --- | ---: |
| 500 ms | [PlayerHealth](game-169-PlayerHealth.md) | 14 |
| 1 s | PlayerStats | 12 |
| 1 s | [PlayerEffects](game-171-PlayerEffects.md) | 13 |
| 1 s | [PlayerXp](game-172-PlayerXp.md) | 11 |
| 2 s | [PlayerInjuries](game-170-PlayerInjuries.md) | 9 |
| 2 s | [PlayerDamage](game-167-PlayerDamage.md) | 10 |

This schedule describes ordinary owner updates. Specific actions can
trigger extra messages and observers receive selected movement modifiers.
A codec does not establish how to evolve a player's values between ticks.
Sending fixed healthy defaults periodically could overwrite current state.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
