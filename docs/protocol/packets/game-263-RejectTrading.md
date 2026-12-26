# RejectTrading

[Packet index](README.md) · Game ID 263 · `86 01 07` · **Both directions**

## Build 42.23.0 reference layout

The recipient declines a [trade request](game-261-RequestTrading.md). The server
consumes a matching invitation and notifies the requester, whose client reports
rejection.

Two i16 references from PlayerRequestPacket. Sender is a local slot in the client
request and an OnlineID on the server relay. Destination is the original requester's
OnlineID.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RejectTrading` and
RejectTradingPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.

## Ruzoid relay

Only the invited primary player can reject a live request from the named
requester generation. On policy approval Ruzoid consumes the invitation and
privately relays the two online IDs in responder then requester order using
reliable unordered delivery. The receiver raises AcceptedTrade with false.
An expired, cancelled or repeated response sends nothing. No inventory
state changes. Evidence includes `RejectTradingPacket.processClient/processServer`
and `PlayerRequestPacket.write`. Server delivery remains **UNVERIFIED**.
