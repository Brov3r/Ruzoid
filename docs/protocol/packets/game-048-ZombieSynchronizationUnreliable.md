# ZombieSynchronizationUnreliable

[Packet index](README.md#two-player-observations) · Game ID 48 · `86 00 30` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 214 | 6–1709 | 51 | R U | 509 | 16893 |
| N | Server | 3658 | 6–2086 | 300 | R U | 11 | 48017 |

Reference: `PacketTypes.PacketType.ZombieSynchronizationUnreliable` and `ZombieSynchronizationUnreliablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Deliver ordinary zombie state to observers. A boolean indicates a neighboring player. An i16 count and conditional ZombiePacket records follow as in [46](game-046-ZombieSimulationUnreliable.md). The receiver applies snapshots to remote zombies.

**UNVERIFIED** — All change masks and prediction corrections.
