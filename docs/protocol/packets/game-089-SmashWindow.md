# SmashWindow

[Packet index](README.md#two-player-observations) · Game ID 89 · `86 00 59` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 16 | 1 | R | 10451 | 15434 |
| M | Server | 2 | 16 | 1 | R | 10454 | 15437 |
| N | Client | 1 | 16 | 1 | R | 558 | 558 |
| N | Server | 1 | 16 | 1 | R | 561 | 561 |

Reference: `PacketTypes.PacketType.SmashWindow` and `SmashWindowPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize an action on a window. A NetObject locates the window using a kind, object index and tile coordinates. A one-byte action follows. Receivers apply the change to that window. N558 and N561 also carry [broken glass](game-137-AddBrokenGlass.md).

## Observed action

M10451 → M10454, M15434 → M15437 and N558 → N561 preserve the complete
envelope in both directions. Each uses `NetObject` kind 1, nonnegative
i16 object index, i32 X, i32 Y and signed byte Z, then action byte 0
(`SmashWindowPacket.Action.smashWindow`). The associated glass occupies
an adjacent square in all three pairs.

**UNVERIFIED** — other actions on the wire, effects on collision and sound.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
