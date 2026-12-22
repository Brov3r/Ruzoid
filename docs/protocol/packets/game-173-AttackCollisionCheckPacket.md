# AttackCollisionCheckPacket

[Packet index](README.md#two-player-observations) · Game ID 173 · `86 00 ad` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 6 | 15 | 1 | RO-0 | 1511 | 1875 |
| N | Client | 12 | 15 | 1 | RO-0 | 9115 | 38011 |

Reference: `PacketTypes.PacketType.AttackCollisionCheckPacket` and `AttackCollisionCheckPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Check an attack collision. The wielder and weapon are followed by an i32 hit count and a short flags field. This check is separate from the hit sequence.

**UNVERIFIED** — Flag meanings, timing window and collision result.

## Build 42.23.0 reference layout

Client to server. ConnectionPlayer i16, weapon instance i32, proposed hit count i32 and i16 flags. The server checks the collision report against the equipped weapon and actor. The count is metadata with no following list.

Source: `PacketTypes.PacketType.AttackCollisionCheckPacket` and `AttackCollisionCheckPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
