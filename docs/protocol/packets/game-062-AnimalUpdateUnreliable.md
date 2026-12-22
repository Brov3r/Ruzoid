# AnimalUpdateUnreliable

[Packet index](README.md#two-player-observations) · Game ID 62 · `86 00 3e` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 178 | 19–2447 | 4 | R U | 10862 | 16859 |
| N | Server | 138 | 19–1290 | 6 | U | 43 | 5848 |

Reference: `PacketTypes.PacketType.AnimalUpdateUnreliable` and `AnimalUpdateUnreliablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Stream animal state to nearby clients. The server uses the AnimalUpdatePacket family with counted animal IDs and movement records. Clients update their representations without a reliable delivery guarantee.

**UNVERIFIED** — Record flags, species-specific fields and lost-update handling.

## Reference layout

The declared client path is UNVERIFIED. Clients report removals and request animals.
Servers distribute removals and animal state. The receiver reconciles its simulated
animals.

Both directions start with i32 deletion count and i16 IDs, then i32 request count. A
client supplies i16 IDs. The reference server layout accepts zero full-save responses
followed by i32 update count and one i16 animal ID plus
[state](game-060-AnimalPacket.md) per entry. Full saves with species data remain
UNVERIFIED.

The reference codec limits each list to 4096 entries.

Build 42.23.0 sources include `PacketTypes.PacketType.AnimalUpdateUnreliable` and
`AnimalUpdateUnreliablePacket`, with AnimalUpdatePacket and AnimalPacket. Multibyte
fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
