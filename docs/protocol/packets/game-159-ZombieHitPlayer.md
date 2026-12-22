# ZombieHitPlayer

[Packet index](README.md#two-player-observations) · Game ID 159 · `86 00 9f` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 22 | 89–105 | 2 | RO-0 | 1374 | 7094 |

Reference: `PacketTypes.PacketType.ZombieHitPlayer` and `ZombieHitPlayerPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report an attack on a player by a zombie. A zombie attack header precedes the target and bite records. The recipient needs live entity identities to resolve the hit.

**UNVERIFIED** — Individual bite flags, hit validation and authoritative health changes.
