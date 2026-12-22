# ZombieSimulationReliable

[Packet index](README.md#two-player-observations) · Game ID 47 · `86 00 2f` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 3 | 33–36 | 2 | R | 3379 | 8092 |
| N | Client | 8 | 33–1017 | 4 | R | 27435 | 46646 |

Reference: `PacketTypes.PacketType.ZombieSimulationReliable` and `ZombieSimulationReliablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report reliable changes to client-simulated zombies. Uses the same counted records as [46](game-046-ZombieSimulationUnreliable.md), with different delivery. The receiver resolves IDs against assigned zombies and can propagate accepted changes.

**UNVERIFIED** — Which state changes require this delivery class and all optional fields.
