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
state and nonempty recipe, trait and book lists remain **UNVERIFIED**.

The reference class assigns bit `10` hex to a reading boolean and
`40` hex to craft history. Both branches are absent from run N.

The [owner schedule](game-168-PlayerStats.md#reference-synchronization-cadence)
does not request these deltas. A saved survivor can have granted recipes
and traits, so replaying the empty lists from N9226 could erase progress.
The [window wound](game-167-PlayerDamage.md) changes individual limbs,
which are absent from mask 08. Ruzoid does not emit these fields on entry.

## Completed handcraft

The server path in `ISHandcraftAction.complete` calls
`HandcraftLogic.performCurrentRecipe`. Only successful input consumption and
output creation in `CraftRecipeData.perform` call
`PlayerCraftHistory.addCraftHistoryCraftedEvent` with `CraftRecipe.getName()`.
This is the short script name, for example `RipClothing`. Each completed
action increments its own count once, irrespective of the output quantity.
The history stamps the actor's current **in-game hours survived**, and calls
`GameServer.sendSyncPlayerFields` with mask `40` hex for that owner.

`SyncPlayerFieldsPacket.writeParam` sends the entire map on reliable
unordered delivery. After the OnlineID and mask come an i32 entry count
and, per distinct recipe, a UTF key, positive i32 count and nonnegative
finite f64 most recent craft time in hours. The receiver calls
`setCraftHistoryFor` for each entry, replacing that counter and time.
Map iteration order has no semantic role. Ruzoid supports the seven
[authorized recipes](game-122-NetTimedAction.md#one-input-handcraft-requests)
below the reference cleanup threshold of 20 distinct keys. The local
save uses [a different string format](game-005-CreatePlayer.md#survival-and-craft-history).
Only a committed action releases this private record. Failure, cancellation,
duplicate references and deferred worker submission cannot increment the
count. Receipt relative to the ordered inventory records and a live mask
`40` body remain **UNVERIFIED**. No synthetic data count as capture coverage.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
