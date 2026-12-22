# ZombieSynchronizationReliable

[Packet index](README.md#two-player-observations) · Game ID 49 · `86 00 31` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 78 | 6–1662 | 9 | R | 456 | 17000 |
| N | Server | 144 | 6–2048 | 72 | R | 140 | 47643 |

Reference: `PacketTypes.PacketType.ZombieSynchronizationReliable` and `ZombieSynchronizationReliablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Deliver reliable zombie state to observers. The same neighbor flag and i16 list as [48](game-048-ZombieSynchronizationUnreliable.md) arrive through reliable delivery. The client resolves missing and existing zombies by ID.

**UNVERIFIED** — All update combinations and the transition between reliable and routine sends.
