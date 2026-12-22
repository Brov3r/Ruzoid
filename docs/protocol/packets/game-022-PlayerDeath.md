# PlayerDeath

[Packet index](README.md#two-player-observations) · Game ID 22 · `86 00 16` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 2 | 1317–2601 | 2 | RO-0 | 2943 | 7176 |

Reference: `PacketTypes.PacketType.PlayerDeath` and `DeadPlayerPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Announce death and place a body in the world. DeadCharacterPacket combines a position, object identity, victim and killer references, a float angle, a front-fall flag, reanimation time and a short index. The player variant also carries character data. The receiver reconciles the dead survivor and its corpse. M later shows [replacement admission](game-008-ConnectCoop.md).

**UNVERIFIED** — Nested clothing, inventory, corpse state and alternative causes of death.
