# BodyPartSync

[Packet index](README.md#two-player-observations) · Game ID 298 · `86 01 2a` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 1 | 61 | 1 | R | 14518 | 14518 |

Reference: `PacketTypes.PacketType.BodyPartSync` and `BodyPartSyncPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize a body part. Player, byte body-part index and a 64-bit parameter mask select a conditional set of body-part fields. Full health snapshots use separate packets.

**UNVERIFIED** — Per-bit payloads, treatment effects and authorization.
