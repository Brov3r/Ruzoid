# GlobalObjects

[Packet index](README.md#two-player-observations) · Game ID 144 · `86 00 90` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 17 | 26–56 | 2 | RO-0 | 487 | 11989 |
| N | Client | 41 | 67 | 1 | R | 43337 | 47977 |
| N | Server | 6 | 56 | 1 | RO-0 | 4279 | 37148 |

Reference: `PacketTypes.PacketType.GlobalObjects` and `GlobalObjectsPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Transfer global object data. The packet carries an object-system buffer. Receivers pass it to the respective global object handler. The observed directions differ in size, so the two payloads cannot be treated as interchangeable.

**UNVERIFIED** — System identifiers, subcommands, nested fields and corresponding world changes.
