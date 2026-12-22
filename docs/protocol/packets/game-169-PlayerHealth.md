# PlayerHealth

[Packet index](README.md#two-player-observations) · Game ID 169 · `86 00 a9` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 1386 | 73 | 1 | RO-14 | 461 | 17066 |
| N | Server | 2706 | 73 | 1 | RO-14 | 18 | 48004 |

Reference: `PacketTypes.PacketType.PlayerHealth` and `PlayerHealthPacket`. Observed sizes are samples, not protocol limits.

## Body part order

N18 has full health. N10152 has one changed body part. The 73 bytes
consist of the three-byte envelope, an i16 OnlineID and exactly 17
big-endian f32 percentages. There is no count or part ID.

`PlayerHealthPacket` traverses `BodyPartType` excluding its sentinel.
The sequence is left and right hand, forearm and upper arm, then upper
and lower torso, head, neck, groin, left and right upper leg, lower leg
and foot. Each pair starts on the left. The codec requires finite
percentages between 0 and 100 inclusive.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
