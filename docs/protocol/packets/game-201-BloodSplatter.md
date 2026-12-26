# BloodSplatter

[Packet index](README.md#two-player-observations) · Game ID 201 · `86 00 c9` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 4 | 28 | 1 | R | 2940 | 7176 |
| N | Server | 2 | 28 | 1 | R | 30245 | 30247 |

Reference: `PacketTypes.PacketType.BloodSplatter`. Observed sizes are samples, not protocol limits.

## Interpretation

Show a blood impact. UTF weapon or effect text precedes five floats for X, Y, Z and horizontal impact direction. Close-kill and radial flags and a byte splatter count follow.

N30245, N30247 and all four M envelopes have a zero-length UTF
prefix, five f32 values, two false flags and a zero count. The encoder
covers this form only. The direction is an XY vector.

**UNVERIFIED** — nonempty effects, enabled flags, nonzero counts and rendering.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)

## Death effect

`IsoGameCharacter.doDeathSplatterAndSounds` first checks the death
effect policy and that the victim is dead. The identified server call
requires the gory branch. `GameServer.sendBloodSplatter` sends the
weapon type or empty UTF, the victim's position with vertical offset,
the hit direction, close-kill and radial flags, then a weapon-dependent
count. Without a weapon the count is zero. No confirmed death with a
matching impact is represented by the admitted glass wounds or empty
shove. A living player's [floor stain](game-094-AddBlood.md#bleeding-on-verified-floors)
cannot justify this packet. No live 201 is emitted on those paths.
