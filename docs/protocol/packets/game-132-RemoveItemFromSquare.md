# RemoveItemFromSquare

[Packet index](README.md#two-player-observations) · Game ID 132 · `86 00 84` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 4 | 14 | 1 | RO-1 | 39094 | 39511 |

Reference: `PacketTypes.PacketType.RemoveItemFromSquare` and `RemoveItemFromSquarePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Remove a specific object from a square. Two i32 coordinates X and Y, one signed floor byte and an i16 object index identify the target. The client removes the indexed object from the loaded square.

N39094, N39101, N39509 and N39511 all have nonnegative indices.
The coordinate tuple precedes the index, unlike
[SmashWindow](game-089-SmashWindow.md). Keep channel 1 ordering for
mutations of object lists.

**UNVERIFIED** — out-of-date object indices and unloaded squares.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
