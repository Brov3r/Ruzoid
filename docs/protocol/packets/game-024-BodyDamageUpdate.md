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

### Ruzoid inspection policy

The accepted [medical check](game-036-AcceptMedicalCheck.md) authorizes
one initial snapshot within 30 seconds. On type 0 the tick verifies the
two current session generations, visibility, same floor and at most two
tiles of separation on each horizontal axis. A permitted read consumes
consent. Type 1 discards any unspent grant for that subject. No persistent
subscription or automatic follow-up is installed. There is no treatment
permission.

The subject's verified [profile](game-005-CreatePlayer.md#initial-body-and-player-state)
supplies overall and individual health. The supported profiles have no
pain moodle or global infection. The snapshot contains tag 50 and all
17 part-health values. A saved scratch also supplies its flag, timer,
wound infection and any dressing fields from the
[shared damage layout](game-167-PlayerDamage.md#shared-survivor-record).
The inspection reports part health and any scratch after a
[window strike](game-167-PlayerDamage.md#bare-handed-window-strike).
It omits bleeding, glass and deep-wound tags whose ID 24 forms remain
**UNVERIFIED**. The complete ID 167 is private to the owner.
**UNVERIFIED** with a second client is a repeat inspection after the
subject [removes a clean rag](game-167-PlayerDamage.md#uncovering-a-window-injury).
The inspection omits the bandage fields when no dressing remains. A
viewer that retains its prior remote body record may still show the
old dressing even though the owner's saved wound is exposed.
The report goes only to the requester. The receiver
applies the tagged fields to its remote damage view, as described by
`BodyDamageUpdatePacket.processClient`. A stale, denied or out-of-range
request produces no data.

**UNVERIFIED** — other tags, clinical effects, live updates and the stock
client's response to a single Ruzoid snapshot.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)
