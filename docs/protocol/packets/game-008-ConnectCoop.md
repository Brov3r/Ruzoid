# ConnectCoop

[Packet index](README.md#two-player-observations) · Game ID 8 · `86 00 08` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 4 | 7–23 | 3 | R | 3161 | 7474 |

Reference: `PacketTypes.PacketType.ConnectCoop` and `ConnectCoopPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Request a cooperative slot. M3161 carries stage byte 1, local slot byte, UTF account and two f32 spawn coordinates. M3166 uses stage 2, the slot twice and grid width. Both follow a death.

**UNVERIFIED** — Other slots, independent split-screen and refusal behavior.
