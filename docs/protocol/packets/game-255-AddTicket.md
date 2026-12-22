# AddTicket

[Packet index](README.md#two-player-observations) · Game ID 255 · `86 00 ff` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 20 | 1 | R | 40833 | 40833 |

Reference: `PacketTypes.PacketType.AddTicket` and `AddTicketPacket`. Observed sizes are samples, not protocol limits.

## New support request

N40833 contains the claimed author and message as i16-length UTF-8
fields followed by a signed i32 ticket ID. The 20-byte request uses
the creation sentinel −1. `AddTicketPacket` substitutes the authenticated
account as author and sends the refreshed [list](game-257-ViewTickets.md)
in N40835.

**UNVERIFIED** — staff replies referring to an existing ticket.
An ordinary player cannot select another account by changing the author.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
