# PVPEvents

[Packet index](README.md#two-player-observations) · Game ID 229 · `86 00 e5` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 3 | 556 | 1 | R | 43261 | 43732 |
| N | Server | 4 | 188–556 | 2 | R | 10133 | 43740 |

Reference: `PacketTypes.PacketType.PVPEvents` and `PVPEventsPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report PvP history. A clear flag controls handling of the log. Event data uses an i32 count and per-event UTF timestamp, attacker and target with three position floats.

**UNVERIFIED** — Nonempty events, retention and access control.
