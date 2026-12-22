# TeleportUserAction

[Packet index](README.md) · Game ID 233 · `86 00 e9` · **Client → server**

## Build 42.23.0 reference layout

The administrator summons the named player. The server issues
[Teleport](game-223-Teleport.md) to the target using the administrator position and
may refresh the user list.

u8 command 0, UTF target username and UTF argument unused by the handler.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.TeleportUserAction` and
TeleportUserActionPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
