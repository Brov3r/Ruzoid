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

## Source-derived layout

Clients and server exchange commands dispatched to an object system. Clients also receive create
(3), remove (4) and update (5) events. This codec never evaluates arguments.

Fields after the three-byte envelope are big-endian.

The client prefixes an i8 local slot (−1 or 0–3) and u8 command tag 2. A server command uses u8
tag 1 without a slot. Both continue with UTF system, UTF command, bool arguments present and an
optional network table. Server tags 3, 4 and 5 instead carry UTF system and square coordinates,
then a network table for 3 and 5 only.

Square coordinates are i32 X, i32 Y and i8 Z in tiles.

The network table subset uses an i32 pair count and a u8 type before each key and value. Tags 0
and 1 carry UTF and f64 respectively. Values can also use 2 for a nested table or 3 for bool.
Local bounds are eight levels and 4096 pairs per table. The parser does not run scripts.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.GlobalObjects`, `GlobalObjectsPacket`,
`CGlobalObjectNetwork, SGlobalObjectNetwork and TableNetworkUtils.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
