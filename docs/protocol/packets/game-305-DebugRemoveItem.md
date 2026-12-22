# DebugRemoveItem

[Packet index](README.md#two-player-observations) · Game ID 305 · `86 01 31` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 12 | 1 | RO-1 | 15211 | 15211 |

Reference: `PacketTypes.PacketType.DebugRemoveItem` and `DebugRemoveItemPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Remove an item using debug controls. The packet uses the inventory removal family and requires a resolved container and item. Treat it as privileged input.

**UNVERIFIED** — Additional debug preconditions, item ownership and resulting inventory changes.
