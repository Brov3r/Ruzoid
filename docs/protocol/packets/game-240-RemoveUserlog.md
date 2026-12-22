# RemoveUserlog

[Packet index](README.md) · Game ID 240 · `86 00 f0` · **Client → server**

## Build 42.23.0 reference layout

An administrator selects a matching note for removal. The server removes it from the
moderation log.

UTF username, log category and entry text.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RemoveUserlog` and
RemoveUserlogPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
