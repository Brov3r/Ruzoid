# GameEntity

[Packet index](README.md#two-player-observations) · Game ID 301 · `86 01 2d` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 108 | 50–79 | 16 | RO-0 | 10523 | 10680 |

Reference: `PacketTypes.PacketType.GameEntity` and `GameEntityNetwork`. Observed sizes are samples, not protocol limits.

## Interpretation

Address a game entity component. An i64 entity ID precedes short player and component identifiers with optional -1 sentinels. The remaining fields depend on the target.

**UNVERIFIED** — Component-specific subcommands and validity checks.
