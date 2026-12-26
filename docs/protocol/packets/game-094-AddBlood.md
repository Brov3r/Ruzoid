# AddBlood

[Packet index](README.md#two-player-observations) · Game ID 94 · `86 00 5e` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 117 | 31 | 1 | R | 1880 | 7248 |
| N | Server | 212 | 31 | 1 | R | 10129 | 30404 |

Reference: `PacketTypes.PacketType.AddBlood` and `AddBloodPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Add visible blood to the map. A float position triple precedes an i32 type and a square reference. The client resolves the square to place blood. See also [201](game-201-BloodSplatter.md).

The square extends `Position` and stores a second XYZ triple of f32
values. N10129 confirms the 31-byte layout, with i32 type between the
two triples. The server must supply a validated world location.

**UNVERIFIED** — mapping between type and rendered assets.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)

## Bleeding on verified floors

`IsoChunk.addBloodSplat` checks the current chunk bounds, resolves the
square at floored X, Y and Z, and requires a solid floor. It sends a
reliable 94 to nearby viewers. The first three f32 values are the
character's world position in tiles. The last three are the integer
square coordinates represented as f32, from `Square.set`.
`AddBloodPacket.processClient` resolves that square's chunk and adds
the floor mark at the exact position. No client acknowledgment follows.

`BodyDamage.Update` scores two per bleeding part, one per scratch
and six per bite. Health of at least 60 suppresses scores through
three. Ruzoid selects only the branch independent of total health,
with at least two open [window or glass wounds](game-167-PlayerDamage.md),
no bites, positive bleeding timers and a score above three. Dressing
a wound clears its bleeding and scratch flags and removes its contribution.
One bleeding scratch alone therefore does not produce a floor mark here.

For score `n`, the source uses `c = (200 / n) / gameMultiplier`.
Two independent integer draws in `[0, floor(c))` call
`IsoGameCharacter.splatBloodFloor` if the first is below `0.3 × c`
or the second is zero, respectively. Each call for a living player
has a 1 in 14 chance of a type in 0–7 and separately a 1 in 50 chance
of a type in 0–19. The server limits publication to the first success
per check. Type ranges do not establish which texture appears.

The tick samples one ordinary 50 ms simulation step per 500 ms private
status period. `GameTime.getMultiplierFromTimeDelta` with unit bias gives
2.4 for that sampled step. Delayed ticks do not replay missed checks.
Only a current, on-foot survivor outside running and aiming, with no
pending inventory change or timed window operation, is eligible. Position
must have zero elevation and lie on an [indexed indoor floor](game-170-PlayerInjuries.md#map-derived-indoor-floor-selection).
The owner and current observers receive the transient effect through
their bounded queues. Observer delivery rechecks the subject generation.
No new wound, stat mutation or permission follows from a stain. There
is no saved stain history or replay to late joiners.

**UNVERIFIED** — live timing relative to the stock simulation, rendering
on Ruzoid, floors outside this set and the reduced-health branch for
scores of three or less. This is separate from the
[death effect](game-201-BloodSplatter.md#death-effect).
