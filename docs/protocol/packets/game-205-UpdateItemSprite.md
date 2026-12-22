# UpdateItemSprite

[Packet index](README.md#two-player-observations) · Game ID 205 · `86 00 cd` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 1 | 26 | 1 | R | 10571 | 10571 |

Reference: `PacketTypes.PacketType.UpdateItemSprite`. Observed sizes are samples, not protocol limits.

## Interpretation

Replace an item sprite. An i32 sprite ID and UTF sprite name precede i32 X, Y, Z and object index. A byte count selects additional i32 sprite IDs.

M10571 contains an empty UTF name and zero extra sprite IDs.
`GameClient.receiveUpdateItemSprite` reads Z and the object index as
i32 values here. The smaller NetObject layout does not apply.

**UNVERIFIED** — name fallback, attached sprites and asset resolution.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)
