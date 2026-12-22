# ZombieDescriptors

[Packet index](README.md#two-player-observations) · Game ID 202 · `86 00 ca` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 6 | 649–1344 | 2 | R | 3018 | 7266 |

Reference: `PacketTypes.PacketType.ZombieDescriptors`. Observed sizes are samples, not protocol limits.

## Interpretation

Load shared zombie descriptors. The receiver loads shared appearance descriptors using the build's save reader. Descriptor identity is separate from an active zombie's network identity.

**UNVERIFIED** — Nested appearance data, version changes and descriptor reuse.
