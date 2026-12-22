# PlayerHit

[Packet index](README.md#two-player-observations) · Game ID 152 · `86 00 98` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 6 | 260–275 | 3 | RO-0 | 1512 | 1876 |
| M | Server | 6 | 260–275 | 3 | RO-0 | 1517 | 1880 |
| N | Client | 12 | 94–276 | 7 | RO-0 | 9116 | 38012 |
| N | Server | 24 | 94–276 | 7 | RO-0 | 9117 | 38016 |

Reference: `PacketTypes.PacketType.PlayerHit` and `PlayerHitPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report a survivor's hit sequence. Player and weapon records precede a byte hit count. Each hit has an i32 type ordinal and a type-specific record. Resolution depends on the equipped weapon, target and attack state.

**UNVERIFIED** — Per-hit subtypes, damage calculation and cancellation.
