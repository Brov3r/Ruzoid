# MessageForAdmin

[Packet index](README.md#two-player-observations) · Game ID 109 · `86 00 6d` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 1 | 61 | 1 | R | 40835 | 40835 |

Reference: `PacketTypes.PacketType.MessageForAdmin` and `MessageForAdminPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Notify an administrator. A UTF message precedes three i32 coordinate fields. The client displays the notification to an authorized operator.

## Ticket notification

N40835 accompanies the [ticket list](game-257-ViewTickets.md) after
N40833. Its UTF-8 notice uses an i16 byte count. All three trailing i32
coordinates are −1, the unlocated variant in `AddTicketPacket`. The
reference targets fully connected sessions with administrative notice
or ticket-answer permission.

**UNVERIFIED** — location-bearing notices and other notification triggers.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
