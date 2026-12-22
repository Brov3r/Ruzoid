# ZombieControl

[Packet index](README.md#two-player-observations) · Game ID 55 · `86 00 37` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 332 | 7 | 1 | R | 577 | 1978 |

Reference: `PacketTypes.PacketType.ZombieControl` and `ZombieControlPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Set the zombie's target. The server supplies a zombie ID and a player reference, both two bytes in M. The client resets the time since the target was last seen. Simulation authority is handled by [ZombieList](game-045-ZombieList.md).

**UNVERIFIED** — Release and reassignment cases.
