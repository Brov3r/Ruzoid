# VehicleRemove

[Packet index](README.md#two-player-observations) · Game ID 76 · `86 00 4c` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 2 | 5 | 1 | RO-0 | 3169 | 3173 |
| N | Server | 1 | 5 | 1 | RO-0 | 5840 | 5840 |

Reference: `PacketTypes.PacketType.VehicleRemove` and `VehicleRemovePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Remove a vehicle from the client's world. A single short vehicle ID follows the header. The client resolves and removes the vehicle representation.

M3169, M3173 and N5840 all carry one nonnegative i16 vehicle ID.
`VehicleRemovePacket` resolves a live vehicle before unregistering the
client representation. The packet supplies no database deletion directive.

**UNVERIFIED** — persistent removal and behavior for stale vehicle references.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
