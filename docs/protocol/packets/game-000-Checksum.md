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

## Reference layout

The receiver compares content or diagnoses a failed comparison.

Subtype i16 1 carries three UTF checksums from the client or three server booleans in
Lua, script, animation order. Client subtype 2 carries first and last i16 group indices
(inclusive, at most ten) and an i16 byte length plus digest per group. The server
returns i16 index and match boolean. Client subtype 3 carries i16 group, i16 file count
(1-20), then UTF path and i8 length plus digest per file. The server returns i16 group,
UTF path and i8 reason (1 different, 2 absent on server, 3 absent on client). Digest
lengths are limited to 64 bytes. Subtype 4 carries UTF diagnostic text either way. No
files are accessed.

Build 42.23.0 sources include `PacketTypes.PacketType.Checksum` and `ChecksumPacket`.
Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
