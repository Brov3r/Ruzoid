# StopSound

[Packet index](README.md#two-player-observations) · Game ID 184 · `86 00 b8` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 3 | 18–27 | 2 | R | 2341 | 7140 |
| M | Server | 1 | 18 | 1 | R | 7141 | 7141 |
| N | Client | 13 | 15–29 | 4 | R | 7798 | 31941 |
| N | Server | 13 | 15–29 | 4 | R | 7801 | 31944 |
| R | Client | 1 | 27 | 1 | R | 483 | 483 |

Reference: `PacketTypes.PacketType.StopSound` and `StopSoundPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Stop a player's sound. N7798–7801 contain a trigger flag, byte object type 2, short player ID and UTF sound. Pair with 177 on the same actor.

**UNVERIFIED** — Other object types and trigger semantics.

[Sanitized fixture tests](../../../crates/protocol/tests/services.rs)
