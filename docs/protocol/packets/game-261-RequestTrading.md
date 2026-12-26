# RequestTrading

[Packet index](README.md#two-player-observations) · Game ID 261 · `86 01 05` · **Both directions**

## Build 42.23.0 evidence

The three-byte header contains the marker and a big-endian game ID.
The size below includes this header and excludes RakNet framing.
S denotes the two-player Ruzoid services run.

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| S | Client | 1 | 7 | 1 | R | 2002 | 2002 |

## Request fields

`RequestTradingPacket` inherits the two references in `PlayerRequestPacket`.
Both are big-endian i16 fields. The sender at offset 3 is a
`ConnectionPlayer` expressed as local slot zero. At offset 5 the
`OnlinePlayer` destination is an online ID in 0 through 1023.
The two numbers belong to different namespaces. Resolve the sender
against its current connection before checking for self-targeting.

The client uses reliable unordered delivery. The reference handler records
the proposed pair and sends a request to the destination. The recorded
client later sent [TradingUIUpdateState](game-266-TradingUIUpdateState.md)
for the same pair. Neither message establishes consent or transfers items.

## Server invitation

`PlayerRequestPacket.parse/write` and `ConnectionPlayer.parse` resolve
the sender slot to its online ID before forwarding. The server sends two
big-endian i16 online IDs in the original order, requester then recipient.
`RequestTradingPacket.processClient` raises the RequestTrade event on
the recipient. This reliable unordered relay is source-derived and remains
**UNVERIFIED** on the wire.

Ruzoid accepts primary-slot requests between distinct nearby generations.
Only one invitation per participant may be outstanding for 30 seconds.
These are local limits. Unavailable targets receive nothing. A private
server message tells the requester the invitation is unavailable. Repeated
pending requests never resend the invitation. The owner checks policy before
queueing a relay and recording the pair. Cancellation leaves no pending pair.
See [acceptance](game-262-AcceptTrading.md), [rejection](game-263-RejectTrading.md)
and [closure](game-266-TradingUIUpdateState.md). Acceptance opens the offer window only when both inventories are available.

[Sanitized fixture tests](../../../crates/protocol/tests/trading.rs)
