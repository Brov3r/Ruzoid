# PVPEvents

[Packet index](README.md#two-player-observations) · Game ID 229 · `86 00 e5` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 3 | 556 | 1 | R | 43261 | 43732 |
| N | Server | 4 | 188–556 | 2 | R | 10133 | 43740 |

Reference: `PacketTypes.PacketType.PVPEvents` and `PVPEventsPacket`. Observed sizes are samples, not protocol limits.

## Build 42.23.0 reference layout

The client queries or clears the PvP history. The server reads only the flag for its
decision, checks access and responds with its own table. The client replaces event
slots.

Bool clear, i32 event count and one row per event. Each row has UTF timestamp,
attacker and target and three f32 tile coordinates X, Y, Z. The writer emits the
table in both directions.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.PVPEvents` and PVPEventsPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
