# Checksum

[Packet index](README.md#two-player-observations) · Game ID 0 · `86 00 00` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 107 | 1 | RO-0 | 78 | 2359 |
| M | Server | 2 | 8 | 1 | RO-0 | 80 | 2361 |
| N | Client | 1 | 107 | 1 | RO-0 | 3238 | 3238 |
| N | Server | 1 | 8 | 1 | RO-0 | 3240 | 3240 |

Reference: `PacketTypes.PacketType.Checksum` and `ChecksumPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Compare content versions during admission. A big-endian i16 comparison subtype selects the payload. The client's initial comparison supplies three length-prefixed checksum strings for Lua, scripts and animations. The server answers with the subtype and three match booleans. A mismatch can start group and file comparisons.

**UNVERIFIED** — Group and file mismatch branches and client error handling.
