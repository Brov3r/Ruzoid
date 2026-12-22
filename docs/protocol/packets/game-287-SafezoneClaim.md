# SafezoneClaim

[Packet index](README.md#two-player-observations) · Game ID 287 · `86 01 1f` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 34 | 1 | R | 46412 | 46412 |

Reference: `PacketTypes.PacketType.SafezoneClaim` and `SafezoneClaimPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Request a safe-zone claim. The inherited safe-house title record precedes four i32 values for rectangle origin, width and height.

N46412 begins with an i16 online player ID and i16-length UTF-8 title.
`SafezoneClaimPacket` constructs its inherited title with `OnlinePlayer`.
Resolve the ID against the sending session before processing the rectangle.

**UNVERIFIED** — claim checks, refusal path, ownership and conflicts.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)
