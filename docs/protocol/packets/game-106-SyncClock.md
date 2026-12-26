# SyncClock

[Packet index](README.md#two-player-observations) · Game ID 106 · `86 00 6a` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 75 | 12 | 1 | R | 454 | 16964 |
| N | Server | 141 | 12 | 1 | R | 112 | 47738 |

Reference: `PacketTypes.PacketType.SyncClock` and `SyncClockPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Publish the world clock. N112 carries a fast-forward flag, f32 hour of day and i32 nights survived. This is separate from clock-offset negotiation.

**UNVERIFIED** — Fast-forward behavior and wrap at long runtimes.

Ruzoid samples one persistent active-time counter on the tick owner. Every
ten active seconds it publishes the current hour and survival counter to
all admitted viewers. The same epoch supplies the [joining calendar](game-007-ConnectedPlayer.md).
An empty world and time spent offline advance neither field. A late tick
only sends the latest reading. This is a snapshot with no client reply.
The persistence policy is local to Ruzoid. No extra fields go on the wire.

[Sanitized fixture tests](../../../crates/protocol/tests/services.rs)
