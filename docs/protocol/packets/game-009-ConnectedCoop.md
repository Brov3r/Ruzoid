# ConnectedCoop

[Packet index](README.md#two-player-observations) · Game ID 9 · `86 00 09` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 2 | 5 | 1 | R | 3163 | 7459 |

Reference: `PacketTypes.PacketType.ConnectedCoop` and `ConnectedCoopPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Grant a cooperative slot. M3163 contains true and the granted local slot byte between the two stages of ID 8.

**UNVERIFIED** — Denials and other slot assignments.
