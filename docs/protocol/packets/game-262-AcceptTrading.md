# AcceptTrading

[Packet index](README.md) · Game ID 262 · `86 01 06` · **Both directions**

## Build 42.23.0 reference layout

The recipient accepts an existing [trade request](game-261-RequestTrading.md). The
server consumes the invitation, opens a trade and notifies the requester, whose
client reports acceptance.

Two i16 references from PlayerRequestPacket. Sender is a local slot in the client
request and an OnlineID on the server relay. Destination is the original requester's
OnlineID.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.AcceptTrading` and
AcceptTradingPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
