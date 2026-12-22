# ObjectChange

[Packet index](README.md#two-player-observations) · Game ID 200 · `86 00 c8` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 77 | 11–81 | 9 | RO-0 | 486 | 7266 |
| N | Server | 22 | 7–64 | 3 | RO-0 | 24364 | 47658 |

Reference: `PacketTypes.PacketType.ObjectChange` and `ObjectChangePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Apply a named change to a world object. A discriminator selects a player, vehicle, dropped item, static moving object or square object locator. The selected object's change handler interprets the rest.

**UNVERIFIED** — Change-specific argument layouts, target lifetimes and dependencies.
