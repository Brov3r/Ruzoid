# Thump

[Packet index](README.md#two-player-observations) · Game ID 56 · `86 00 38` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 20 | 9–18 | 2 | R | 2156 | 15436 |
| M | Server | 18 | 9–18 | 2 | R | 2157 | 15442 |
| N | Client | 3 | 9–18 | 2 | R | 560 | 29141 |
| N | Server | 5 | 9–18 | 2 | R | 566 | 29145 |

Reference: `PacketTypes.PacketType.Thump` and `ThumpPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize a zombie striking a world object. A short zombie reference, one-byte thump kind and object reference select the animation and target. The target can include a square location. The receiver looks up the affected object. Actual damage is separate from the thump animation.

**UNVERIFIED** — All object kinds and transitions to destroyed objects.

## Reference layout

A client reports a thumping zombie. The server relays to interested observers, who set
its thump variable and target.

i16 zombie, u8 thump ordinal (0 none, 1 door, 2 claw, 3 bang) and the target. The moving
reference consists of u8 kind and i16 ID. Kinds 1, 6 and 7 append the square (i32 X/Y
and i8 Z in tiles). Other defined kinds cover none, player, zombie, animal and vehicle.

Build 42.23.0 sources include `PacketTypes.PacketType.Thump` and `ThumpPacket`, with
MovingObject and NetworkVariables.ThumpType. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
