# AcceptMedicalCheck

[Packet index](README.md#two-player-observations) · Game ID 36 · `86 00 24` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 5 | 7 | 1 | R | 11910 | 12599 |
| N | Server | 2 | 7 | 1 | R | 11914 | 12601 |

Reference: `PacketTypes.PacketType.AcceptMedicalCheck` and `AcceptMedicalCheckPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Accept a medical check. N11910–11914 change the accepting player's local slot to its online ID before delivery, keeping the requesting player's online ID. Both are shorts.

Both shorts in N11910 are zero. The first is a local slot and the second
is a different character's OnlineID. The comparison for self-targeting
only makes sense after resolving the sender. A syntactically valid reply
does not establish that the matching request is still pending.

Ruzoid uses an accepted request as a one-use grant for an
[inspection](game-024-BodyDamageUpdate.md). It expires in 30 seconds and
is scoped to the requester and the consenting session generation.

**UNVERIFIED** — Refusal behavior and stock-client expiry policy.
