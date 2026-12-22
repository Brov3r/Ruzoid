# SyncNonPvpZone

[Packet index](README.md#two-player-observations) · Game ID 195 · `86 00 c3` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 33 | 1 | R | 47753 | 47753 |
| N | Server | 1 | 33 | 1 | R | 47755 | 47755 |

Reference: `PacketTypes.PacketType.SyncNonPvpZone` and `SyncNonPvpZonePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize a non-PvP zone. The serialized non-PvP zone precedes a removal flag. Applying it requires zone identity and permission checks.

N47753 and N47755 match exactly. `NonPvpZone.save` serializes i32 X,
Y, X2, Y2 and size, followed by an i16-length UTF-8 title and a false
removal byte. The size equals the sum of the two side lengths.

**UNVERIFIED** — removals, overlapping-zone policy and unobserved edits.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)
