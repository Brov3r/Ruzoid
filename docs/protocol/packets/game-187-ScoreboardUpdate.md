# ScoreboardUpdate

[Packet index](README.md#two-player-observations) · Game ID 187 · `86 00 bb` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| L | Client | 7 | 3 | 1 | R | 193 | 2877 |
| M | Client | 16 | 3 | 1 | R | 437 | 7987 |
| M | Server | 16 | 7–47 | 4 | R | 439 | 7991 |
| N | Client | 8 | 3 | 1 | R | 4117 | 47826 |
| N | Server | 8 | 29–47 | 2 | R | 4119 | 47828 |
| R | Client | 5 | 3 | 1 | R | 620 | 1197 |

Reference: `PacketTypes.PacketType.ScoreboardUpdate` and `ScoreboardUpdatePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

List online players. N4117 is an empty request. The no-Steam answer contains an i32 count and UTF account, UTF display name and short ping in milliseconds per player. M439 is empty. N4119 and N4139 have one and two entries.

**UNVERIFIED** — Steam extension and hidden-user policies.

[Sanitized fixture tests](../../../crates/protocol/tests/services.rs)
