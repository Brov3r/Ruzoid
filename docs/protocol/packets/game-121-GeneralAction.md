# GeneralAction

For a pending [building window](game-122-NetTimedAction.md#building-window-request)
the tick matches the cancelling session generation and timed reference
before dropping an unsubmitted reservation. A queued write is already
owned by SQLite. Its result determines the outcome. No new decision or
success reply follows a cancellation.

[Packet index](README.md#two-player-observations) · Game ID 121 · `86 00 79` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 6 | 7 | 1 | RO-1 | 9096 | 30870 |
| R | Client | 1 | 7 | 1 | RO-1 | 483 | 483 |

Reference: `PacketTypes.PacketType.GeneralAction` and `GeneralActionPacket`. Observed sizes are samples, not protocol limits.

## Cancel an action

All observed requests use the seven-byte cancellation form. N9096 and
N15476 contain a u8 action reference, state byte zero (Reject) and an
i16 local player slot of zero after the envelope. `Action.write` defines
the common header. `GeneralActionPacket.processServer` requests a stop
for the matching action. The identifier belongs to the sending session.
See [NetTimedAction](game-122-NetTimedAction.md) for action requests
and server results.

R483 cancels R55. In the local services recording, frames 816 and 2676
cancel the respective `ISUnequipAction` requests in 608 and 2575.
Each cancellation uses reliable ordered channel 1 and the original
one-byte action reference. A stale cancellation cannot apply to a
different session or another active reference.

`GeneralActionPacket.processServer` invokes `ActionManager.stop` for the
referenced action. [ItemTransaction](game-120-ItemTransaction.md) uses
a separate counter. N9638 and N9656 both use reference 7 for different
operations. A matching byte on a transfer does not identify a timed
action that this packet can stop. Zero is reserved by `Action.set` and
`ActionManager.remove`. It cannot identify a live operation.

**UNVERIFIED** — other states and any server response on this ID.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
