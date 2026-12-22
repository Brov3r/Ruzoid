# GetModData

[Packet index](README.md#two-player-observations) · Game ID 208 · `86 00 d0` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| L | Client | 2 | 3 | 1 | R | 212 | 1344 |
| M | Client | 4 | 3 | 1 | R | 451 | 7485 |
| N | Client | 1 | 3 | 1 | R | 4131 | 4131 |
| R | Client | 1 | 3 | 1 | R | 638 | 638 |

Reference: `PacketTypes.PacketType.GetModData` and `GetModDataPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Request global mod data. N4131 is an empty envelope invoking the server's mod-data hook. There is no mandatory mod payload on the wire here.

**UNVERIFIED** — Mod-specific replies and their ordering.

[Sanitized fixture tests](../../../crates/protocol/tests/services.rs)
