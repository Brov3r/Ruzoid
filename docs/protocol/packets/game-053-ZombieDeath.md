# ZombieDeath

[Packet index](README.md#two-player-observations) · Game ID 53 · `86 00 35` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 2 | 891 | 1 | RO-0 | 30244 | 30248 |

Reference: `PacketTypes.PacketType.ZombieDeath` and `DeadZombiePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Announce zombie death. The common DeadCharacterPacket prefix carries death location, corpse and character identifiers, fall orientation and reanimation fields as in [22](game-022-PlayerDeath.md). The zombie variant includes body data used to create its remains.

**UNVERIFIED** — Per-item corpse data and alternative death layouts.
