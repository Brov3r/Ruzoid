# FactionChangeTag

[Packet index](README.md#two-player-observations) · Game ID 249 · `86 00 f9` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 20 | 1 | R | 36499 | 36499 |

Reference: `PacketTypes.PacketType.FactionChangeTag` and `FactionChangeTagPacket`. Observed sizes are samples, not protocol limits.

## Setting a tag

N36499 is 20 bytes. A UTF faction title is followed by a true presence
byte, a UTF tag and four big-endian bytes of packed ABGR color. Each UTF
uses an i16 byte count. The tag must contain one through four UTF-16 code
units according to `FactionChangeTagPacket`. The server checks ownership,
eligibility and conflicts before sending [FactionSync](game-253-FactionSync.md)
in N36505–36506.

The default `FactionPlayersRequiredForTag` is one. `Faction.canCreateTag`
includes the founder in that count, consistent with the owner-only N
snapshot. Ruzoid permits the authenticated founder to set an alphanumeric
tag, reserves its lowercase spelling within the world and preserves all
32 color bits. The server sends a new 253 only after SQLite commits.
An invalid or duplicate change produces no success reply.

**UNVERIFIED** — an absent tag in a change request. Absence is observed
in a newly created faction's snapshot.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
