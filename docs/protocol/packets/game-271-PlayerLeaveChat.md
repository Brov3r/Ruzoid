# PlayerLeaveChat

[Packet index](README.md) · Game ID 271 · `86 01 0f` · **Server → client**

## Build 42.23.0 reference layout

The server signals lost membership. The client ignores departures from permanent
channels and removes supported group or private chat state.

i32 chat ID and i32 ChatType value in that order. See
ChatManager.processLeaveChatPacket.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.PlayerLeaveChat` and
GameClient.receivePlayerLeaveChat.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
