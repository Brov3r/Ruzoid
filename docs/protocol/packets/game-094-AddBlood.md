# AddBlood

[Packet index](README.md#two-player-observations) · Game ID 94 · `86 00 5e` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 117 | 31 | 1 | R | 1880 | 7248 |
| N | Server | 212 | 31 | 1 | R | 10129 | 30404 |

Reference: `PacketTypes.PacketType.AddBlood` and `AddBloodPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Add visible blood to the map. A float position triple precedes an i32 type and a square reference. The client resolves the square to place blood. See also [201](game-201-BloodSplatter.md).

The square extends `Position` and stores a second XYZ triple of f32
values. N10129 confirms the 31-byte layout, with i32 type between the
two triples. The server must supply a validated world location.

**UNVERIFIED** — mapping between type and rendered assets.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)
