# TeleportToHimUserAction

[Packet index](README.md) · Game ID 234 · `86 00 ea` · **Client → server**

## Build 42.23.0 reference layout

The administrator travels to the named player. The server issues
[Teleport](game-223-Teleport.md) to the administrator using the target position and
may refresh the user list.

u8 command 0, UTF target username and UTF argument unused by the handler.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.TeleportToHimUserAction` and
TeleportToHimUserActionPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
