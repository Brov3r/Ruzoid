# PlayerRole

[Packet index](README.md#two-player-observations) · Game ID 304 · `86 01 30` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 9 | 57 | 1 | RO-0 | 448 | 7478 |
| N | Server | 5 | 57–156 | 2 | RO-0 | 4120 | 5934 |

Reference: `PacketTypes.PacketType.PlayerRole` and `PlayerRolePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Publish a player's role. Short online ID, UTF role and description, four f32 color components, i32 position, byte capability count, capability bytes and a read-only flag. N4120 has 98 capabilities. N4123 matches the ordinary user role in the admission message.

**UNVERIFIED** — Role edits and privilege transitions.

[Sanitized fixture tests](../../../crates/protocol/tests/services.rs)
