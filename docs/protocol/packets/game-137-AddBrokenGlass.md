# AddBrokenGlass

[Packet index](README.md#two-player-observations) · Game ID 137 · `86 00 89` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 12 | 1 | R | 10451 | 15434 |
| M | Server | 2 | 12 | 1 | R | 10454 | 15437 |
| N | Client | 1 | 12 | 1 | R | 558 | 558 |
| N | Server | 1 | 12 | 1 | R | 561 | 561 |

Reference: `PacketTypes.PacketType.AddBrokenGlass` and `AddBrokenGlassPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Add broken glass after a window event. Two i32 tile coordinates and one signed floor byte locate the glass. The server relays the change and observers apply it to the square. N558 and N561 also contain [89](game-089-SmashWindow.md).

M10451 → M10454, M15434 → M15437 and N558 → N561 preserve the glass
envelope exactly. In every case the glass coordinates identify an
adjacent square on the same floor as the [window](game-089-SmashWindow.md).
The two events have independent positions.

**UNVERIFIED** — placement on unavailable squares and associated injury behavior.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
