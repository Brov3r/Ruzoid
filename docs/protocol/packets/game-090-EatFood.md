# EatFood

[Packet index](README.md#two-player-observations) · Game ID 90 · `86 00 5a` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 2 | 140–144 | 2 | R | 28883 | 31328 |

Reference: `PacketTypes.PacketType.EatFood` and `EatFoodPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Apply a food consumption update. A player reference, f32 portion and serialized food item describe consumption. The receiving player updates food-related state.

**UNVERIFIED** — Food subclass data, portion interpretation across items and nutrition rules.
