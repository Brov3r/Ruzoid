# Cheats

[Packet index](README.md#two-player-observations) · Game ID 222 · `86 00 de` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 2 | 10–11 | 2 | RO-0 | 8940 | 13961 |
| N | Server | 6 | 10–12 | 3 | RO-0 | 8941 | 47394 |

Reference: `PacketTypes.PacketType.Cheats` and `CheatsPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize player cheat settings. The player reference precedes the cheat-settings serialization. Receipt alone cannot grant administrative permission.

**UNVERIFIED** — Individual capabilities, allowed transitions and denial path.
