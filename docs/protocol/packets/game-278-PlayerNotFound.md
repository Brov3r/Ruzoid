# PlayerNotFound

[Packet index](README.md) · Game ID 278 · `86 01 16` · **Server → client**

## Build 42.23.0 reference layout

The server reports a missing private-chat destination. ChatManager processes the
failed lookup for the named player.

UTF destination player name.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.PlayerNotFound` and
GameClient.receivePlayerNotFound.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
