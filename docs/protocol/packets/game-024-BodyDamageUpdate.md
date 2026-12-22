# BodyDamageUpdate

[Packet index](README.md#two-player-observations) · Game ID 24 · `86 00 18` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 3 | 8 | 1 | R | 11962 | 14797 |
| N | Server | 12 | 17–182 | 7 | R | 11971 | 14680 |

Reference: `PacketTypes.PacketType.BodyDamageUpdate` and `BodyDamageUpdatePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Coordinate inspection of another player's injuries. A type byte selects the operation. Two player references identify the current and remote survivor. An update carries a tagged body-damage stream. Inspection controls can omit it. The client updates a remote health view. See [medical requests](game-035-RequestMedicalCheck.md).

N11962 and N12629 use type 0 to start updates. N14797 uses type 1
to stop them. Each request carries i16 local slot zero and i16 remote
OnlineID. A matched medical check is still required before authorization.

The server sends type 2 with i16 requester and subject OnlineIDs.
`BodyDamageSync` optionally emits tag 50 followed by f32 overall health,
byte pain level, boolean fake infection and f32 infection. Each part starts
with 64 and a byte index, then tagged fields and terminator 65. One more
65 ends the complete update.

| Tag | Payload | Meaning |
| --- | --- | --- |
| 1 | f32 | Part health |
| 2, 7 | boolean | Bandaged, scratched |
| 12, 13, 16 | f32 | Bandage life, scratch time, wound infection |
| 17 | boolean | Infected wound |
| 24 | UTF | Bandage type |
| 25 | boolean | Bandage experience flag |
| 35 | UTF | Splint item |

The tagged forms match `BodyPart.sync`. N11971 and N12649 include all
17 parts. N12315 has a summary and one part, N13736 only a summary.
N12603, N12770 and N14566 cover wound, health and bandage deltas.

**UNVERIFIED** — other tags, clinical effects and authorization revocation.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)
