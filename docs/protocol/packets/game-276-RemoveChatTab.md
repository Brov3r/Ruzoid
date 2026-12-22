# RemoveChatTab

[Packet index](README.md) · Game ID 276 · `86 01 14` · **Server → client**

## Build 42.23.0 reference layout

The server withdraws a chat tab. The client removes the matching tab.

i16 tab ID. See ChatManager.processRemoveTabPacket.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RemoveChatTab` and
GameClient.receiveRemoveChatTab.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
