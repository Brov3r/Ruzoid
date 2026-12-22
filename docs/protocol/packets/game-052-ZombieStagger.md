# ZombieStagger

[Packet index](README.md#two-player-observations) · Game ID 52 · `86 00 34` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 28 | 21 | 1 | RO-0 | 1429 | 7128 |
| N | Client | 1 | 21 | 1 | RO-0 | 29328 | 29328 |
| N | Server | 1 | 21 | 1 | RO-0 | 29333 | 29333 |

Reference: `PacketTypes.PacketType.ZombieStagger` and `ZombieStaggerPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Propagate a zombie stagger. A zombie reference identifies the affected entity. The fall structure carries the reaction. Both directions occur in N, where receivers use it to update the zombie animation.

**UNVERIFIED** — Fall parameters, collision cause and validation of client authority.
