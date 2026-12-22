# AddItemInInventory

[Packet index](README.md#two-player-observations) · Game ID 220 · `86 00 dc` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 2 | 48–64 | 2 | R | 14329 | 43055 |

Reference: `PacketTypes.PacketType.AddItemInInventory` and `AddItemInInventoryPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Deliver inventory additions. The player reference precedes a short item count and independently sized item saves. The item registry and save version are needed to reconstruct them.

**UNVERIFIED** — Allowed item types, nested containers, permission checks and persistence.
