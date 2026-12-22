# ViewTickets

[Packet index](README.md#two-player-observations) · Game ID 257 · `86 01 01` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 2 | 5–11 | 2 | R | 19559 | 40557 |
| N | Server | 3 | 7–26 | 2 | R | 19567 | 40835 |

Reference: `PacketTypes.PacketType.ViewTickets` and `ViewTicketsPacket`. Observed sizes are samples, not protocol limits.

## List request and reply

Client N19559 (5 bytes) has an empty UTF author filter. N40557 (11 bytes)
carries a specific author. `ViewTicketsPacket` limits ordinary sessions
to their own records regardless of the filter. UTF fields use i16 lengths
in bytes.

The server starts with a big-endian i32 count. N19567 and N40560 have
zero rows (7 bytes). N40835 has one (26 bytes). Each row in
`GameServer.sendTickets` contains UTF author, UTF message, i32 ticket ID,
one viewed byte and one answer-presence byte. The latter is false here.

**UNVERIFIED** — replies with multiple tickets or an embedded answer.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
