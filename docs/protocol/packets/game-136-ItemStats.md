# ItemStats

[Packet index](README.md#two-player-observations) · Game ID 136 · `86 00 88` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 4 | 29 | 1 | RO-0 | 4782 | 5331 |
| N | Server | 2 | 29 | 1 | RO-0 | 9456 | 10129 |

Reference: `PacketTypes.PacketType.ItemStats` and `ItemStatsPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Update mutable item statistics. Container identity and item ID precede i32 condition and uses, f32 remaining fraction and conditional fluid and food state. The client applies the changes to the resolved item.

**UNVERIFIED** — Per-type food and fluid layouts.
