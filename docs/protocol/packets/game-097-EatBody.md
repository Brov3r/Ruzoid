# EatBody

[Packet index](README.md#two-player-observations) · Game ID 97 · `86 00 61` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 6–17 | 2 | R | 7210 | 7279 |
| M | Server | 2 | 6–17 | 2 | R | 7212 | 7284 |

Reference: `PacketTypes.PacketType.EatBody`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize feeding on a body. GameClient.receiveEatBody reads a short zombie ID, a type byte and a type-specific target or feeding parameters. The shortest records carry only ID and type. The receiving actor changes feeding state.

**UNVERIFIED** — All target types and exact timing units.
