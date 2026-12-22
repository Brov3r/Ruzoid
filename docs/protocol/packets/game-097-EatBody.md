# EatBody

[Packet index](README.md#two-player-observations) · Game ID 97 · `86 00 61` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 6–17 | 2 | R | 7210 | 7279 |
| M | Server | 2 | 6–17 | 2 | R | 7212 | 7284 |

Reference: `PacketTypes.PacketType.EatBody`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize feeding on a body. GameClient.receiveEatBody reads a short zombie ID, a type byte and a type-specific target or feeding parameters. The shortest records carry only ID and type. The receiving actor changes feeding state.

**UNVERIFIED** — All target types and exact timing units.

## Source-derived layout

The sender changes a zombie's feeding target. The server resolves the zombie and forwards to
relevant peers. The client applies the target and animation state if the subject and target
exist.

Fields after the three-byte envelope are big-endian.

i16 zombie ID and u8 target kind. Kind 0 clears the target. Kinds 1 and 2 add bool kneeling, f32
eating speed and f32 event delay. Kind 1 ends with i32 static moving object index and three f32
tile coordinates. Kind 2 ends with i16 player OnlineID.

Build 42.23.0 sources include `PacketTypes.PacketType.EatBody`, `GameClient.sendEatBody,
GameClient.receiveEatBody, GameServer.receiveEatBody`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
