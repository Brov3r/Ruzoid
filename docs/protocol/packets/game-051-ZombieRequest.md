# ZombieRequest

[Packet index](README.md#two-player-observations) · Game ID 51 · `86 00 33` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 118 | 7–123 | 13 | R | 556 | 16837 |
| N | Client | 103 | 7–29 | 7 | R | 28 | 47922 |

Reference: `PacketTypes.PacketType.ZombieRequest` and `ZombieRequestPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Request data for unknown zombies. The client sends an i16 count followed by i16 zombie IDs. The server resolves requested entities for the simulation peer. This is separate from the server's [authority list](game-045-ZombieList.md).

**UNVERIFIED** — Exact mapping to subsequent synchronization records and missing-ID behavior.
