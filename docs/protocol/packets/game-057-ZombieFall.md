# ZombieFall

[Packet index](README.md#two-player-observations) · Game ID 57 · `86 00 39` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 6 | 6 | 1 | RO-0 | 1661 | 6422 |
| N | Client | 1 | 6 | 1 | RO-0 | 29481 | 29481 |

Reference: `PacketTypes.PacketType.ZombieFall` and `ZombieFallPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report a zombie's fall orientation. A short zombie ID precedes a boolean indicating a forward fall. The server looks up an existing corpse and updates its fall orientation before notifying nearby players.

**UNVERIFIED** — Server rejection and observer notification on an invalid assignment.
